/// Something started once by a click or a key press that asks the server.
pub mod act;
/// Asking again for something that changes, and keeping only the latest answer.
pub mod asking;
/// Asking the server, and reading its answers and refusals.
pub mod http;
/// The one socket that tells what changes, and the subscriptions on it.
pub mod live;
/// A list read from the server a page at a time.
pub mod paged;
/// What failed, and how it is told on the page.
pub mod problem;
/// What the client asks the server and what it answers, put together before it is sent.
pub mod request;
/// What an author works on, shown at once and sent to the server one change at a time.
pub mod working_copy;
