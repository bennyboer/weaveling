use gloo_net::http::RequestBuilder;
use js_sys::{Promise, Uint8Array};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortSignal, ProgressEvent, XmlHttpRequest};

use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::{Body, Request, Response};

impl Request {
    /// Sends it to the server over the network, and reads the whole answer.
    /// It fails as if the server could not be reached when it cannot be sent or its answer breaks off.
    pub(crate) async fn sent(self) -> Result<Response, ApiError> {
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
    let headers = match request.get_response_header("content-type") {
        Ok(Some(kind)) => vec![("content-type".to_owned(), kind)],
        _ => Vec::new(),
    };
    let body = match status {
        204 | 205 | 304 => None,
        _ => request.response_text().ok().flatten(),
    };

    Ok(Response::answered(
        status,
        headers,
        body.map(String::into_bytes).unwrap_or_default(),
    ))
}
