use std::sync::{Arc, Mutex};

use axum::extract::FromRequestParts;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use tokio::sync::mpsc;

use crate::{Closed, Frame};

/// How many frames wait on either side before the sender waits too.
const WAITING_AT_MOST: usize = 64;

/// One end of a socket within the page, the other end being held by the page's client.
pub struct Socket {
    sending: mpsc::Sender<Frame>,
    heard: mpsc::Receiver<Frame>,
    taking_at_most: Option<usize>,
}

impl Socket {
    /// Both ends of a socket: one for the client, one carried to the app on the request by `Arriving`.
    pub fn pair() -> (Self, Self) {
        let (to_one, from_other) = mpsc::channel(WAITING_AT_MOST);
        let (to_other, from_one) = mpsc::channel(WAITING_AT_MOST);

        (
            Self {
                sending: to_other,
                heard: from_other,
                taking_at_most: None,
            },
            Self {
                sending: to_one,
                heard: from_one,
                taking_at_most: None,
            },
        )
    }

    pub async fn send(&mut self, frame: Frame) -> Result<(), Closed> {
        self.sending.send(frame).await.map_err(|_| Closed)
    }

    /// The next frame, or nothing once the other end is gone.
    /// A frame larger than this end takes is refused, and the socket is then closed.
    pub async fn recv(&mut self) -> Option<Result<Frame, Closed>> {
        let frame = self.heard.recv().await?;
        if self
            .taking_at_most
            .is_some_and(|most| crate::in_the_page::size(&frame) > most)
        {
            self.heard.close();
            return Some(Err(Closed));
        }

        Some(Ok(frame))
    }
}

fn size(frame: &Frame) -> usize {
    match frame {
        Frame::Text(text) => text.len(),
        Frame::Binary(bytes) => bytes.len(),
        Frame::Close(_) => 0,
    }
}

/// The app's end of a socket, put on the request by the page's client so the route asking for a socket takes it.
#[derive(Clone)]
pub struct Arriving(Arc<Mutex<Option<Socket>>>);

impl Arriving {
    pub fn new(socket: Socket) -> Self {
        Self(Arc::new(Mutex::new(Some(socket))))
    }

    fn taken(&self) -> Option<Socket> {
        self.0.lock().expect("arriving socket lock poisoned").take()
    }
}

/// A request asking for a socket, answered with the app's end the request carries.
pub struct Upgrade(Socket);

impl<S: Send + Sync> FromRequestParts<S> for Upgrade {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Arriving>()
            .and_then(Arriving::taken)
            .map(Self)
            .ok_or_else(|| StatusCode::UPGRADE_REQUIRED.into_response())
    }
}

impl Upgrade {
    /// Refuses any frame from the client larger than `bytes`, closing the socket.
    pub fn taking_at_most(self, bytes: usize) -> Self {
        Self(Socket {
            taking_at_most: Some(bytes),
            ..self.0
        })
    }

    /// Serves the socket beside whatever else runs, and answers the request that it switched to it.
    pub fn on_upgrade<F, Fut>(self, serve: F) -> Response
    where
        F: FnOnce(Socket) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        drop(runtime::spawn(serve(self.0)));

        StatusCode::SWITCHING_PROTOCOLS.into_response()
    }
}
