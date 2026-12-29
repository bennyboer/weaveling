use admission::Caller::SignedIn;
use admission::{RouteOptions, Routes, TimeLimit};
use axum::Extension;
use axum::extract::State;
use axum::response::Response;
use axum::routing;
use eventsourcing::Agent;
use futures_util::FutureExt;
use socket_ends::Ends;
use sockets::{Frame, Socket, Upgrade};
use tokio::sync::mpsc;

use crate::connection::Connection;
use crate::live_scenes::{LARGEST_SCENE, LiveScenes};

/// The largest message a client may send at once.
/// It fits the largest scene with room for its envelope. So an edit too large for its scene is
/// refused by the scene and its writer is told, instead of the socket closing and the client
/// sending the same edit again once it is back.
pub const LARGEST_SENT: usize = LARGEST_SCENE + 64 * 1024;

/// How many envelopes already waiting are heard together at most,
/// so that the edits among them are stored in one go.
const HEARD_AT_ONCE: usize = 64;

pub fn router(live: LiveScenes) -> Routes {
    Routes::new()
        .route(
            "/scenes/sync",
            routing::get(attach),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::Streaming,
            },
        )
        .with_state(live)
}

async fn attach(
    upgrade: Upgrade,
    State(live): State<LiveScenes>,
    Extension(agent): Extension<Agent>,
    ends: Ends,
) -> Response {
    upgrade
        .taking_at_most(LARGEST_SENT)
        .on_upgrade(move |socket| stay(socket, live, agent, ends))
}

async fn stay(mut socket: Socket, live: LiveScenes, agent: Agent, ends: Ends) {
    let (to_client, mut outgoing) = mpsc::unbounded_channel();
    let mut connection = Connection::new(live, agent, to_client);
    let ended = ends.reached();
    tokio::pin!(ended);

    loop {
        tokio::select! {
            end = &mut ended => {
                _ = socket.send(Frame::Close(Some(end.closing()))).await;
                break;
            }
            Some(frame) = outgoing.recv() => {
                if socket.send(Frame::Binary(frame.into())).await.is_err() {
                    break;
                }
            }
            heard = socket.recv() => match heard {
                Some(Ok(Frame::Binary(bytes))) => {
                    let mut together = vec![bytes];
                    let mut closed = false;
                    while together.len() < HEARD_AT_ONCE {
                        match socket.recv().now_or_never() {
                            Some(Some(Ok(Frame::Binary(bytes)))) => together.push(bytes),
                            Some(Some(Ok(_))) => {}
                            Some(Some(Err(_)) | None) => {
                                closed = true;
                                break;
                            }
                            None => break,
                        }
                    }
                    connection.hear_all(&together).await;
                    if closed {
                        break;
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => break,
            },
            scene = connection.access_changed() => connection.ask_again(scene).await,
        }
    }
}
