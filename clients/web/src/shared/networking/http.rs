use std::cell::RefCell;
use std::rc::Rc;

use accounts_contract::refused::NOT_SIGNED_IN;
use gloo_net::http::{Request, RequestBuilder, Response};
use js_sys::{Promise, Uint8Array};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortSignal, Headers, ProgressEvent, ResponseInit, XmlHttpRequest};

const PROBLEM: &str = "application/problem+json";
const IF_MATCH: &str = "If-Match";

thread_local! {
    static NO_LONGER_SIGNED_IN: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

pub(crate) fn when_no_longer_signed_in(told: impl Fn() + 'static) {
    NO_LONGER_SIGNED_IN.with(|kept| *kept.borrow_mut() = Some(Rc::new(told)));
}

fn no_longer_signed_in() {
    let told = NO_LONGER_SIGNED_IN.with(|kept| kept.borrow().clone());
    if let Some(told) = told {
        told();
    }
}

pub(crate) fn refused_as(failed: &ApiError, kind: &str) -> bool {
    matches!(failed, ApiError::Rejected(refusal) if refusal.kind.as_deref() == Some(kind))
}

/// Waits a moment before something is asked again.
pub async fn a_moment(milliseconds: i32) {
    let waited = js_sys::Promise::new(&mut |resolve, _| {
        _ = web_sys::window()
            .expect("the client runs in a window")
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, milliseconds);
    });
    _ = JsFuture::from(waited).await;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    Rejected(Refusal),
    NotFound(&'static str),
    Outdated(&'static str),
    Overtaken,
    Offline,
    Unexpected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub kind: Option<String>,
    pub detail: String,
    pub particulars: Vec<(String, Particular)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Particular {
    Count(i64),
    Text(String),
    Texts(Vec<String>),
}

pub(crate) fn made_on(request: RequestBuilder, version: u64) -> RequestBuilder {
    request.header(IF_MATCH, &format!("\"{version}\""))
}

pub(crate) async fn sent(request: RequestBuilder) -> Result<Response, ApiError> {
    request.send().await.map_err(|_| ApiError::Offline)
}

pub(crate) async fn sent_with(
    request: RequestBuilder,
    body: &impl Serialize,
) -> Result<Response, ApiError> {
    request
        .json(body)
        .map_err(|_| ApiError::Unexpected)?
        .send()
        .await
        .map_err(|_| ApiError::Offline)
}

pub(crate) async fn sent_bytes(
    request: RequestBuilder,
    bytes: &[u8],
) -> Result<Response, ApiError> {
    request
        .body(Uint8Array::from(bytes))
        .map_err(|_| ApiError::Unexpected)?
        .send()
        .await
        .map_err(|_| ApiError::Offline)
}

/// Posts bytes and tells how much of them has been sent, as a fraction from 0 to 1, while they go.
/// The answer comes back as a response like any other, so it is checked and parsed the same way.
/// Given a signal, the request is aborted once the signal is, and fails as if the server could not be reached.
pub(crate) async fn posted_watched(
    url: &str,
    bytes: &[u8],
    watched: impl Fn(f64) + 'static,
    halted: Option<&AbortSignal>,
) -> Result<Response, ApiError> {
    if halted.is_some_and(AbortSignal::aborted) {
        return Err(ApiError::Offline);
    }
    let request = XmlHttpRequest::new().map_err(|_| ApiError::Unexpected)?;
    request
        .open("POST", url)
        .map_err(|_| ApiError::Unexpected)?;
    let progress = Closure::<dyn Fn(ProgressEvent)>::new(move |event: ProgressEvent| {
        if event.length_computable() && event.total() > 0.0 {
            watched(event.loaded() / event.total());
        }
    });
    request
        .upload()
        .map_err(|_| ApiError::Unexpected)?
        .set_onprogress(Some(progress.as_ref().unchecked_ref()));
    let ended = Promise::new(&mut |resolve, reject| {
        request.set_onload(Some(&resolve));
        request.set_onerror(Some(&reject));
        request.set_onabort(Some(&reject));
    });
    request
        .send_with_opt_u8_array(Some(bytes))
        .map_err(|_| ApiError::Offline)?;
    let halting = halted.map(|halted| {
        let aborted = request.clone();
        let halting = Closure::<dyn Fn()>::new(move || {
            let _ = aborted.abort();
        });
        halted.set_onabort(Some(halting.as_ref().unchecked_ref()));

        (halted, halting)
    });
    let answered = JsFuture::from(ended).await;
    drop(progress);
    if let Some((halted, halting)) = halting {
        halted.set_onabort(None);
        drop(halting);
    }
    answered.map_err(|_| ApiError::Offline)?;

    answer_of(&request)
}

fn answer_of(request: &XmlHttpRequest) -> Result<Response, ApiError> {
    let status = request.status().map_err(|_| ApiError::Unexpected)?;
    let headers = Headers::new().map_err(|_| ApiError::Unexpected)?;
    if let Ok(Some(kind)) = request.get_response_header("content-type") {
        headers
            .set("content-type", &kind)
            .map_err(|_| ApiError::Unexpected)?;
    }
    let init = ResponseInit::new();
    init.set_status(status);
    init.set_headers(&headers);
    let body = match status {
        204 | 205 | 304 => None,
        _ => request.response_text().ok().flatten(),
    };

    web_sys::Response::new_with_opt_str_and_init(body.as_deref(), &init)
        .map(Response::from)
        .map_err(|_| ApiError::Unexpected)
}

/// Gets what lies at `url` and reads it as a `T`; `subject` names what is asked for when it is not found.
pub(crate) async fn got<T: DeserializeOwned>(
    url: &str,
    subject: &'static str,
) -> Result<T, ApiError> {
    let response = crate::shared::networking::http::sent(Request::get(url)).await?;

    crate::shared::networking::http::parsed(response, subject).await
}

pub(crate) async fn parsed<T: DeserializeOwned>(
    response: Response,
    subject: &'static str,
) -> Result<T, ApiError> {
    checked(response, subject)
        .await?
        .json()
        .await
        .map_err(|_| ApiError::Unexpected)
}

pub(crate) async fn checked(
    response: Response,
    subject: &'static str,
) -> Result<Response, ApiError> {
    if response.ok() {
        return Ok(response);
    }

    match response.status() {
        401 => {
            let failed = rejection(response).await;
            if refused_as(&failed, NOT_SIGNED_IN) {
                no_longer_signed_in();
            }
            Err(failed)
        }
        400 | 403 | 409 | 413 | 422 | 429 => Err(rejection(response).await),
        404 => Err(ApiError::NotFound(subject)),
        412 => Err(ApiError::Outdated(subject)),
        _ => Err(ApiError::Unexpected),
    }
}

pub(crate) async fn rejection(response: Response) -> ApiError {
    let status = response.status();
    let a_problem = response
        .headers()
        .get("content-type")
        .is_some_and(|kind| kind.starts_with(PROBLEM));
    let Ok(body) = response.text().await else {
        return ApiError::Unexpected;
    };

    let refusal = if a_problem {
        serde_json::from_str(&body).ok().and_then(refusal_from)
    } else if status == 400 && !body.trim().is_empty() {
        Some(Refusal {
            kind: None,
            detail: body,
            particulars: Vec::new(),
        })
    } else {
        None
    };

    refusal.map_or(ApiError::Unexpected, ApiError::Rejected)
}

fn refusal_from(mut told: Map<String, Value>) -> Option<Refusal> {
    let detail = told.remove("detail")?.as_str()?.to_owned();
    let kind = told
        .remove("type")
        .and_then(|kind| kind.as_str().map(str::to_owned));
    told.remove("status");
    let particulars = told
        .into_iter()
        .filter_map(|(name, value)| {
            let particular = match value {
                Value::Number(count) => Particular::Count(count.as_i64()?),
                Value::String(text) => Particular::Text(text),
                Value::Array(listed) => Particular::Texts(
                    listed
                        .into_iter()
                        .map(|each| each.as_str().map(str::to_owned))
                        .collect::<Option<_>>()?,
                ),
                _ => return None,
            };

            Some((name, particular))
        })
        .collect();

    Some(Refusal {
        kind,
        detail,
        particulars,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn refusal_in(document: Value) -> Option<Refusal> {
        match document {
            Value::Object(told) => refusal_from(told),
            _ => None,
        }
    }

    #[test]
    fn a_problem_tells_its_kind_its_detail_and_its_particulars() {
        // when: a problem with a kind, a detail and particulars is told
        let refusal = refusal_in(json!({
            "type": "project-name-too-long",
            "status": 400,
            "detail": "project name must be at most 200 characters, got 240",
            "max": 200,
            "actual": 240,
            "name": "The loom",
        }));

        // then: the refusal carries all three, particulars in order of their names
        assert_eq!(
            refusal,
            Some(Refusal {
                kind: Some("project-name-too-long".to_owned()),
                detail: "project name must be at most 200 characters, got 240".to_owned(),
                particulars: vec![
                    ("actual".to_owned(), Particular::Count(240)),
                    ("max".to_owned(), Particular::Count(200)),
                    ("name".to_owned(), Particular::Text("The loom".to_owned())),
                ],
            })
        );
    }

    #[test]
    fn a_problem_without_a_kind_still_tells_its_detail() {
        // when: a problem with a detail and no kind is told
        let refusal = refusal_in(json!({ "detail": "refused" })).expect("a refusal");

        // then: it is a refusal of no kind with that detail
        assert_eq!(refusal.kind, None);
        assert_eq!(refusal.detail, "refused");
    }

    #[test]
    fn a_problem_without_a_detail_is_no_refusal() {
        // expect: a problem with a kind and no detail tells no refusal
        assert_eq!(refusal_in(json!({ "type": "project-deleted" })), None);
    }

    #[test]
    fn what_is_neither_a_count_nor_a_text_is_left_out() {
        // when: a problem with a fraction, a flag and a list is told
        let refusal = refusal_in(json!({
            "type": "kind",
            "detail": "refused",
            "fraction": 0.5,
            "flag": true,
            "list": [1],
        }))
        .expect("a refusal");

        // then: none of them is a particular
        assert_eq!(refusal.particulars, Vec::new());
    }
}
