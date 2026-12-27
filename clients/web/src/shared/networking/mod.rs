/// Something started once by a click or a key press that asks the server.
pub mod act;
/// Asking again for something that changes, and keeping only the latest answer.
pub mod asking;
/// Asking the server, and reading its answers and refusals.
pub mod http;
/// Asking the app that runs in the same page, in the build that runs without a server.
#[cfg(feature = "in-page")]
pub mod in_page;
/// The one socket that tells what changes, and the subscriptions on it.
pub mod live;
/// Sending requests to the server over the network, in the build that has one.
#[cfg(not(feature = "in-page"))]
mod over_the_network;
/// A list read from the server a page at a time.
pub mod paged;
/// What failed, and how it is told on the page.
pub mod problem;
/// What the client asks the server and what it answers, put together before it is sent.
pub mod request;
/// What is still on its way to the server, which a reload waits for.
pub mod unsent;
/// What an author works on, shown at once and sent to the server one change at a time.
pub mod working_copy;
