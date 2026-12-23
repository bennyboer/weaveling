use axum::extract::FromRequestParts;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};

use crate::{Closed, Closing, Frame};

/// A request asking for a socket, answered by a WebSocket.
pub struct Upgrade(WebSocketUpgrade);

impl<S: Send + Sync> FromRequestParts<S> for Upgrade {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        WebSocketUpgrade::from_request_parts(parts, state)
            .await
            .map(Self)
            .map_err(IntoResponse::into_response)
    }
}

impl Upgrade {
    /// Refuses any message from the client larger than `bytes`, closing the socket.
    pub fn taking_at_most(self, bytes: usize) -> Self {
        Self(self.0.max_message_size(bytes).max_frame_size(bytes))
    }

    pub fn on_upgrade<F, Fut>(self, serve: F) -> Response
    where
        F: FnOnce(Socket) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.0.on_upgrade(|socket| serve(Socket(socket)))
    }
}

/// A socket served over a WebSocket.
pub struct Socket(WebSocket);

impl Socket {
    pub async fn send(&mut self, frame: Frame) -> Result<(), Closed> {
        self.0
            .send(crate::served::message(frame))
            .await
            .map_err(|_| Closed)
    }

    /// The next frame, or nothing once the socket is gone. Pings and pongs are left to the WebSocket.
    pub async fn recv(&mut self) -> Option<Result<Frame, Closed>> {
        loop {
            let frame = match self.0.recv().await? {
                Err(_) => Err(Closed),
                Ok(Message::Text(text)) => Ok(Frame::Text(text.as_str().to_owned())),
                Ok(Message::Binary(bytes)) => Ok(Frame::Binary(bytes)),
                Ok(Message::Close(closing)) => Ok(Frame::Close(closing.map(|closing| Closing {
                    code: closing.code,
                    reason: closing.reason.as_str().to_owned(),
                }))),
                Ok(Message::Ping(_) | Message::Pong(_)) => continue,
            };

            return Some(frame);
        }
    }
}

fn message(frame: Frame) -> Message {
    match frame {
        Frame::Text(text) => Message::Text(text.into()),
        Frame::Binary(bytes) => Message::Binary(bytes),
        Frame::Close(closing) => Message::Close(closing.map(|closing| CloseFrame {
            code: closing.code,
            reason: closing.reason.into(),
        })),
    }
}
