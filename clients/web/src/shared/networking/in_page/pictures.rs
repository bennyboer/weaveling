use js_sys::{Array, Promise, Uint8Array};
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::wasm_bindgen;
use web_sys::{Blob, BlobPropertyBag};

use crate::shared::networking::in_page::Asked;

#[wasm_bindgen(raw_module = "../js/shell.js")]
extern "C" {
    #[wasm_bindgen(js_name = fetchingPicturesWith)]
    fn fetching_pictures_with(fetch: &Closure<dyn Fn(String) -> Promise>);
}

/// Has the editor's scripts fetch each picture from the app in the page, instead of from a server.
pub(super) fn offered() {
    let fetch = Closure::<dyn Fn(String) -> Promise>::new(
        crate::shared::networking::in_page::pictures::promised,
    );
    fetching_pictures_with(&fetch);
    fetch.forget();
}

fn promised(address: String) -> Promise {
    wasm_bindgen_futures::future_to_promise(async move {
        crate::shared::networking::in_page::pictures::fetched(&address)
            .await
            .map(JsValue::from)
            .ok_or_else(|| JsValue::from_str("the picture could not be fetched"))
    })
}

/// The picture the app in the page answers for that address, as a blob of the type it tells.
/// There is none where the app refuses it.
pub(crate) async fn fetched(address: &str) -> Option<Blob> {
    let answered = crate::shared::networking::in_page::answering()
        .answer(Asked {
            method: "GET".to_owned(),
            address: address.to_owned(),
            headers: Vec::new(),
            body: Vec::new(),
        })
        .await;
    if !(200..300).contains(&answered.status) {
        return None;
    }
    let typed = BlobPropertyBag::new();
    if let Some((_, content_type)) = answered
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
    {
        typed.set_type(content_type);
    }
    let parts = Array::of1(&Uint8Array::from(answered.body.as_slice()));

    Blob::new_with_u8_array_sequence_and_options(&parts, &typed).ok()
}
