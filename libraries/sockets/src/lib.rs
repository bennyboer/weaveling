pub mod in_the_page;
#[cfg(served)]
mod served;

use axum::body::Bytes;
use thiserror::Error;

#[cfg(not(served))]
pub use in_the_page::{Socket, Upgrade};
#[cfg(served)]
pub use served::{Socket, Upgrade};

/// What travels over a socket either way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Text(String),
    Binary(Bytes),
    Close(Option<Closing>),
}

/// Why a socket closes, as a code the client reads and a reason in a few words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closing {
    pub code: u16,
    pub reason: String,
}

/// The socket is gone: its other end closed or left, or it sent more than it may.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("the socket is closed")]
pub struct Closed;

#[cfg(test)]
mod tests;
