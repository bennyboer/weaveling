use gloo_net::http::{Method, RequestBuilder};
use js_sys::Uint8Array;
use serde::Serialize;
use serde::de::DeserializeOwned;
use web_sys::AbortSignal;

use crate::shared::networking::http::ApiError;

const CONTENT_TYPE: &str = "Content-Type";
const JSON: &str = "application/json";

/// What the client asks the server: the method, the address and what goes along with it.
/// It is put together first and sent as a whole, so the way it travels is chosen only when it is sent.
pub(crate) struct Request {
    method: Method,
    url: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Option<Body>,
    halted: Option<AbortSignal>,
}

enum Body {
    Text(String),
    Bytes(Vec<u8>),
}

impl Request {
    fn to(method: Method, url: &str) -> Self {
        Self {
            method,
            url: url.to_owned(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
            halted: None,
        }
    }

    pub(crate) fn get(url: &str) -> Self {
        Self::to(Method::GET, url)
    }

    pub(crate) fn post(url: &str) -> Self {
        Self::to(Method::POST, url)
    }

    pub(crate) fn put(url: &str) -> Self {
        Self::to(Method::PUT, url)
    }

    pub(crate) fn patch(url: &str) -> Self {
        Self::to(Method::PATCH, url)
    }

    pub(crate) fn delete(url: &str) -> Self {
        Self::to(Method::DELETE, url)
    }

    /// Adds each pair to the query of the address, after those already there.
    pub(crate) fn query<'a, V: AsRef<str>>(
        mut self,
        pairs: impl IntoIterator<Item = (&'a str, V)>,
    ) -> Self {
        self.query.extend(
            pairs
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value.as_ref().to_owned())),
        );
        self
    }

    pub(crate) fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Given a signal, the request is aborted once the signal is.
    pub(crate) fn halted_by(mut self, halted: Option<&AbortSignal>) -> Self {
        self.halted = halted.cloned();
        self
    }

    /// Sends the body as JSON and says so in its content type.
    pub(crate) fn json(self, body: &impl Serialize) -> Result<Self, ApiError> {
        let text = serde_json::to_string(body).map_err(|_| ApiError::Unexpected)?;
        let mut request = self.header(CONTENT_TYPE, JSON);
        request.body = Some(Body::Text(text));

        Ok(request)
    }

    pub(crate) fn bytes(mut self, bytes: &[u8]) -> Self {
        self.body = Some(Body::Bytes(bytes.to_vec()));
        self
    }

    /// Sends it to the server over the network, and reads the whole answer.
    /// It fails as if the server could not be reached when it cannot be sent or its answer breaks off.
    pub(crate) async fn sent_over_the_network(self) -> Result<Response, ApiError> {
        let mut built = RequestBuilder::new(&self.url)
            .method(self.method)
            .query(
                self.query
                    .iter()
                    .map(|(name, value)| (name.as_str(), value)),
            )
            .abort_signal(self.halted.as_ref());
        for (name, value) in &self.headers {
            built = built.header(name, value);
        }
        let request = match self.body {
            None => built.build().map_err(|_| ApiError::Offline)?,
            Some(Body::Text(text)) => built.body(text).map_err(|_| ApiError::Unexpected)?,
            Some(Body::Bytes(bytes)) => built
                .body(Uint8Array::from(bytes.as_slice()))
                .map_err(|_| ApiError::Unexpected)?,
        };
        let answer = request.send().await.map_err(|_| ApiError::Offline)?;
        let status = answer.status();
        let headers = answer.headers().entries().collect();
        let body = answer.binary().await.map_err(|_| ApiError::Offline)?;

        Ok(Response::answered(status, headers, body))
    }
}

/// What the server answered: its status, its headers and its whole body.
pub(crate) struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    pub(crate) fn answered(status: u16, headers: Vec<(String, String)>, body: Vec<u8>) -> Self {
        Self {
            status,
            headers,
            body,
        }
    }

    pub(crate) fn status(&self) -> u16 {
        self.status
    }

    /// Whether the server did what was asked, as a status from 200 to 299 tells.
    pub(crate) fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The value of the header of that name, whatever case either is written in.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(each, _)| each.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn json<T: DeserializeOwned>(&self) -> Result<T, ApiError> {
        serde_json::from_slice(&self.body).map_err(|_| ApiError::Unexpected)
    }

    pub(crate) fn text(&self) -> Result<&str, ApiError> {
        std::str::from_utf8(&self.body).map_err(|_| ApiError::Unexpected)
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Deserialize, PartialEq)]
    struct Told {
        name: String,
    }

    #[test]
    fn query_pairs_are_kept_in_the_order_they_are_added() {
        // when: pairs are added in two calls
        let request = Request::get("/api/blocks")
            .query([("token", "t_1")])
            .query([("after", String::from("b_2"))]);

        // then: both are kept, the first ones first
        assert_eq!(
            request.query,
            vec![
                ("token".to_owned(), "t_1".to_owned()),
                ("after".to_owned(), "b_2".to_owned()),
            ]
        );
    }

    #[test]
    fn a_json_body_says_its_content_type() {
        // when: a body is sent as JSON
        let request = Request::post("/api/projects")
            .json(&["The loom"])
            .expect("it is serialized");

        // then: it carries the text and says it is JSON
        assert_eq!(
            request.headers,
            vec![(CONTENT_TYPE.to_owned(), JSON.to_owned())]
        );
        assert!(matches!(request.body, Some(Body::Text(text)) if text == r#"["The loom"]"#));
    }

    #[test]
    fn a_header_is_found_whatever_its_case() {
        // given: an answer with a header written in lower case
        let response = Response::answered(
            200,
            vec![("etag".to_owned(), "\"3\"".to_owned())],
            Vec::new(),
        );

        // expect: it is found by its name in any case
        assert_eq!(response.header("ETag"), Some("\"3\""));
        assert_eq!(response.header("If-Match"), None);
    }

    #[test]
    fn only_a_status_from_200_to_299_is_ok() {
        // expect: the edges of the range are told apart
        assert!(Response::answered(200, Vec::new(), Vec::new()).ok());
        assert!(Response::answered(299, Vec::new(), Vec::new()).ok());
        assert!(!Response::answered(199, Vec::new(), Vec::new()).ok());
        assert!(!Response::answered(300, Vec::new(), Vec::new()).ok());
    }

    #[test]
    fn the_body_is_read_as_json_or_as_text() {
        // given: an answer with a JSON body
        let response = Response::answered(200, Vec::new(), br#"{"name":"Ada"}"#.to_vec());

        // expect: it reads as what it tells and as its text
        assert_eq!(
            response.json::<Told>(),
            Ok(Told {
                name: "Ada".to_owned()
            })
        );
        assert_eq!(response.text(), Ok(r#"{"name":"Ada"}"#));
    }

    #[test]
    fn a_body_that_is_not_what_is_asked_for_is_unexpected() {
        // given: an answer whose body is no JSON and no text
        let response = Response::answered(200, Vec::new(), vec![0xff, 0xfe]);

        // expect: reading it either way is unexpected
        assert_eq!(response.json::<Told>(), Err(ApiError::Unexpected));
        assert_eq!(response.text(), Err(ApiError::Unexpected));
    }
}
