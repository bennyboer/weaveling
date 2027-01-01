use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::wasm_bindgen;
use web_sys::HtmlElement;

#[wasm_bindgen(raw_module = "../js/comment.js")]
extern "C" {
    #[wasm_bindgen(js_name = commentEditorLoaded, catch)]
    pub(super) async fn comment_editor_fetched() -> Result<JsValue, JsValue>;

    pub type CommentEditor;

    #[wasm_bindgen(constructor)]
    pub fn new(
        host: &HtmlElement,
        held: &str,
        changed: &Closure<dyn Fn(bool)>,
        save: &Closure<dyn Fn()>,
        mentioning: &Closure<dyn Fn(Option<String>)>,
        mention_key: &Closure<dyn Fn(String) -> bool>,
    ) -> CommentEditor;

    #[wasm_bindgen(method)]
    pub fn mention(this: &CommentEditor, kind: &str, id: &str, name: &str);

    #[wasm_bindgen(method)]
    pub fn written(this: &CommentEditor) -> String;

    #[wasm_bindgen(method, js_name = saysNothing)]
    pub fn says_nothing(this: &CommentEditor) -> bool;

    #[wasm_bindgen(method, js_name = toggleBold)]
    pub fn toggle_bold(this: &CommentEditor);

    #[wasm_bindgen(method, js_name = toggleItalic)]
    pub fn toggle_italic(this: &CommentEditor);

    #[wasm_bindgen(method, js_name = hasSelection)]
    pub fn has_selection(this: &CommentEditor) -> bool;

    #[wasm_bindgen(method, js_name = setLink)]
    pub fn set_link(this: &CommentEditor, typed: &str) -> bool;

    #[wasm_bindgen(method)]
    pub fn focus(this: &CommentEditor);

    #[wasm_bindgen(method)]
    pub fn destroy(this: &CommentEditor);
}

/// The editor as the composer holds it, with what it calls back, which must live as long as it does.
pub(super) struct Held {
    pub(super) editor: CommentEditor,
    pub(super) _changed: Closure<dyn Fn(bool)>,
    pub(super) _save: Closure<dyn Fn()>,
    pub(super) _mentioning: Closure<dyn Fn(Option<String>)>,
    pub(super) _mention_key: Closure<dyn Fn(String) -> bool>,
}
