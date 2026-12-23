use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::routing;
use tower::ServiceExt;

use crate::in_the_page::{Arriving, Socket, Upgrade};
use crate::{Closed, Closing, Frame};

fn text(said: &str) -> Frame {
    Frame::Text(said.to_owned())
}

async fn echoing(upgrade: Upgrade) -> Response {
    upgrade
        .taking_at_most(8)
        .on_upgrade(|mut socket| async move {
            while let Some(Ok(frame)) = socket.recv().await {
                if socket.send(frame).await.is_err() {
                    return;
                }
            }
        })
}

fn an_echo() -> Router {
    Router::new().route("/echo", routing::get(echoing))
}

fn asking_for_a_socket(arriving: Option<Arriving>) -> Request<Body> {
    let mut request = Request::builder().uri("/echo");
    if let Some(arriving) = arriving {
        request = request.extension(arriving);
    }

    request.body(Body::empty()).expect("a request")
}

#[tokio::test]
async fn frames_travel_both_ways_between_the_ends() {
    // given: both ends of a socket
    let (mut client, mut app) = Socket::pair();

    // when: each end sends a frame
    client
        .send(text("hello"))
        .await
        .expect("the app's end is there");
    app.send(Frame::Binary(Bytes::from_static(b"\x01\x02")))
        .await
        .expect("the client's end is there");

    // then: the other end hears it
    assert_eq!(app.recv().await, Some(Ok(text("hello"))));
    assert_eq!(
        client.recv().await,
        Some(Ok(Frame::Binary(Bytes::from_static(b"\x01\x02"))))
    );
}

#[tokio::test]
async fn an_end_gone_ends_what_the_other_hears() {
    // given: both ends of a socket
    let (mut client, app) = Socket::pair();

    // when: the app's end goes
    drop(app);

    // then: the client hears nothing more, and cannot send
    assert_eq!(client.recv().await, None);
    assert_eq!(client.send(text("anyone?")).await, Err(Closed));
}

#[tokio::test]
async fn the_route_asking_for_a_socket_takes_the_end_the_request_carries() {
    // given: the app's end carried on the request
    let (mut client, app) = Socket::pair();

    // when: the route asking for a socket is asked
    let answer = an_echo()
        .oneshot(asking_for_a_socket(Some(Arriving::new(app))))
        .await
        .expect("the router answers");

    // then: it switched to the socket, which echoes what the client says
    assert_eq!(answer.status(), StatusCode::SWITCHING_PROTOCOLS);
    client
        .send(text("ping"))
        .await
        .expect("the socket is served");
    assert_eq!(client.recv().await, Some(Ok(text("ping"))));
    // and: a close is heard as a frame like any other
    let closing = Frame::Close(Some(Closing {
        code: 4000,
        reason: "bye".to_owned(),
    }));
    client
        .send(closing.clone())
        .await
        .expect("the socket is served");
    assert_eq!(client.recv().await, Some(Ok(closing)));
}

#[tokio::test]
async fn a_request_carrying_no_socket_is_told_to_upgrade() {
    // when: the route asking for a socket is asked without one
    let answer = an_echo()
        .oneshot(asking_for_a_socket(None))
        .await
        .expect("the router answers");

    // then: it is refused as needing an upgrade
    assert_eq!(answer.status(), StatusCode::UPGRADE_REQUIRED);
}

#[tokio::test]
async fn a_frame_larger_than_the_route_takes_closes_the_socket() {
    // given: a socket served by a route taking eight bytes at most
    let (mut client, app) = Socket::pair();
    an_echo()
        .oneshot(asking_for_a_socket(Some(Arriving::new(app))))
        .await
        .expect("the router answers");

    // when: the client sends nine
    client
        .send(text("123456789"))
        .await
        .expect("the socket is served");

    // then: the socket closes without an echo
    assert_eq!(client.recv().await, None);
}
