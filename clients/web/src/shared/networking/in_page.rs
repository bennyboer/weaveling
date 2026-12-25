use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use sockets::in_the_page::Socket;
use web_sys::AbortSignal;

use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::{Body, Request, Response};

/// Pictures the client and its scripts fetch from the app in the page.
pub(crate) mod pictures;
mod socket;

/// A request the client hands to the app running in the same page, in plain parts.
/// The address is a path with its query, as the app's routes read it.
pub struct Asked {
    pub method: String,
    pub address: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// What the app in the page answered.
pub struct Answered {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// The app in the page, as the client asks it instead of a server.
pub trait Answering {
    fn answer(&self, asked: Asked) -> Pin<Box<dyn Future<Output = Answered>>>;

    /// Asks for a socket, handing over the app's end with the request, and tells the status it was answered with.
    /// A socket is open once the app answers that it switched to it.
    fn connect(&self, asked: Asked, socket: Socket) -> Pin<Box<dyn Future<Output = u16>>>;

    /// Forgets all the work the app kept in this browser and starts it afresh.
    fn start_afresh(&self);
}

thread_local! {
    static ANSWERING: RefCell<Option<Rc<dyn Answering>>> = const { RefCell::new(None) };
}

/// Hands each request and each socket the client opens from now on to that app.
/// It is called once, before the client starts.
pub fn answered_by(app: impl Answering + 'static) {
    ANSWERING.with(|kept| *kept.borrow_mut() = Some(Rc::new(app)));
    crate::shared::networking::in_page::socket::offered();
    crate::shared::networking::in_page::pictures::offered();
}

/// The app the client was handed.
/// A build for the page always has one, so asking before it was handed is a mistake in the build.
pub(crate) fn answering() -> Rc<dyn Answering> {
    ANSWERING
        .with(|kept| kept.borrow().clone())
        .expect("the app in the page is handed over before the client starts")
}

impl Request {
    /// Hands it to the app in the page, and reads its answer.
    /// It waits for the page's next turn first, as an answer over the network always does,
    /// so whatever sent it has finished before the answer comes.
    /// It fails as if the server could not be reached when its signal was aborted by then.
    pub(crate) async fn sent(self) -> Result<Response, ApiError> {
        crate::shared::networking::http::a_moment(0).await;
        if self.halted.as_ref().is_some_and(AbortSignal::aborted) {
            return Err(ApiError::Offline);
        }
        let asked = Asked {
            method: self.method.as_str().to_owned(),
            address: crate::shared::networking::in_page::address_with(&self.url, &self.query),
            headers: self.headers,
            body: match self.body {
                None => Vec::new(),
                Some(Body::Text(text)) => text.into_bytes(),
                Some(Body::Bytes(bytes)) => bytes,
            },
        };
        let answered = crate::shared::networking::in_page::answering()
            .answer(asked)
            .await;

        Ok(Response::answered(
            answered.status,
            answered.headers,
            answered.body,
        ))
    }
}

/// Posts bytes to the app in the page, and tells they are all sent once it has answered.
/// Nothing travels, so there is no progress to tell on the way.
pub(crate) async fn posted_watched(
    url: &str,
    bytes: &[u8],
    watched: impl Fn(f64) + 'static,
    halted: Option<&AbortSignal>,
) -> Result<Response, ApiError> {
    let answered = Request::post(url)
        .bytes(bytes)
        .halted_by(halted)
        .sent()
        .await;
    if answered.is_ok() {
        watched(1.0);
    }

    answered
}

/// The address with the query pairs added, after a query it may already have.
pub(crate) fn address_with(url: &str, query: &[(String, String)]) -> String {
    if query.is_empty() {
        return url.to_owned();
    }
    let added = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(query)
        .finish();
    let joined = if url.contains('?') { '&' } else { '?' };

    format!("{url}{joined}{added}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(listed: &[(&str, &str)]) -> Vec<(String, String)> {
        listed
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn an_address_without_query_pairs_stays_as_it_is() {
        // expect: neither a bare address nor one with a query changes
        assert_eq!(address_with("/api/blocks", &[]), "/api/blocks");
        assert_eq!(address_with("/api/blocks?a=1", &[]), "/api/blocks?a=1");
    }

    #[test]
    fn query_pairs_start_the_query_or_follow_the_one_there() {
        // expect: the pairs start a query on a bare address
        assert_eq!(
            address_with("/api/blocks", &pairs(&[("token", "t_1")])),
            "/api/blocks?token=t_1"
        );
        // and: follow a query the address already has
        assert_eq!(
            address_with("/api/blocks?a=1", &pairs(&[("token", "t_1")])),
            "/api/blocks?a=1&token=t_1"
        );
    }

    #[test]
    fn query_values_are_encoded_as_a_form_encodes_them() {
        // expect: spaces, plus signs, at signs and ampersands are escaped the way the browser does
        assert_eq!(
            address_with("/api/guests", &pairs(&[("search", "ada +1@x&y")])),
            "/api/guests?search=ada+%2B1%40x%26y"
        );
    }
}
