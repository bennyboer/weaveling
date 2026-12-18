use feedback_contract::CommentBlockDTO;
use leptos::logging::warn;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::wasm_bindgen;
use web_sys::HtmlElement;

use crate::feedback::mentioning::{Mentionable, Someone};
use crate::feedback::model::{CommentBlock, FeedbackKind};
use crate::icons;
use crate::icons::Icon;
use crate::speech;

#[wasm_bindgen(raw_module = "/js/comment.js")]
extern "C" {
    #[wasm_bindgen(js_name = commentEditorLoaded, catch)]
    async fn comment_editor_fetched() -> Result<JsValue, JsValue>;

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
struct Held {
    editor: CommentEditor,
    _changed: Closure<dyn Fn(bool)>,
    _save: Closure<dyn Fn()>,
    _mentioning: Closure<dyn Fn(Option<String>)>,
    _mention_key: Closure<dyn Fn(String) -> bool>,
}

/// Where a comment is written: the editor of the reading view's own, fetched the first time a comment is begun,
/// with a toolbar for bold, italics and a link, and a field for a link's address.
/// Typing "@" offers the project's members to mention, where they are known here.
/// What is written is handed over as blocks, never as markup.
/// What the writer is told before saving, such as who reads it, stands between the field and its buttons.
pub fn composer(
    held: Vec<CommentBlock>,
    kind: FeedbackKind,
    saved_as: &'static str,
    saving: Signal<bool>,
    save: impl Fn(Vec<CommentBlock>) + Copy + Send + Sync + 'static,
    cancel: impl Fn() + Copy + Send + Sync + 'static,
    told_before_saving: impl IntoView + 'static,
) -> impl IntoView {
    let composer = Composer::new();
    let saved = move || {
        if let Some(written) = composer.written() {
            save(written);
        }
    };
    let host = NodeRef::<html::Div>::new();
    host.on_load(move |host| composer.load_into(host, &held, saved));
    on_cleanup(move || composer.destroy());

    html::div()
        .class("composer")
        .on(ev::keydown, move |event| {
            if event.key() == "Escape" && !composer.linking.get_untracked() {
                event.prevent_default();
                event.stop_propagation();
                cancel();
            }
        })
        .child((
            move || match composer.linking.get() {
                false => toolbar(composer).into_any(),
                true => link_field(composer).into_any(),
            },
            comment_host(composer, host, kind),
            move || offering(composer),
            told_before_saving,
            html::div().class("composer-actions").child((
                html::button()
                    .r#type("button")
                    .class("primary")
                    .disabled(move || composer.not_to_be_saved() || saving.get())
                    .on(ev::click, move |_| saved())
                    .child(speech::said(saved_as)),
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| cancel())
                    .child(speech::said("cancel")),
            )),
        ))
}

/// The editor a comment is written in, once it is fetched and made, and what goes on around it:
/// whether it holds anything, whether a link is being set, and whom an "@" offers to mention.
#[derive(Clone, Copy)]
struct Composer {
    editor: StoredValue<Option<Held>, LocalStorage>,
    ready: RwSignal<bool>,
    blank: RwSignal<bool>,
    linking: RwSignal<bool>,
    /// What was typed after an "@", while someone is being mentioned.
    asked: RwSignal<Option<String>>,
    /// Which of those offered keys would choose.
    highlighted: RwSignal<usize>,
    offered: Memo<Vec<Someone>>,
}

impl Composer {
    fn new() -> Self {
        let asked = RwSignal::new(None::<String>);
        let mentionable = use_context::<Mentionable>();

        Self {
            editor: StoredValue::new_local(None),
            ready: RwSignal::new(false),
            blank: RwSignal::new(true),
            linking: RwSignal::new(false),
            asked,
            highlighted: RwSignal::new(0),
            offered: Memo::new(move |_| match (asked.get(), mentionable) {
                (Some(typed), Some(mentionable)) => mentionable.matching(&typed),
                _ => Vec::new(),
            }),
        }
    }

    /// Fetches the editor, the first time, and makes it in the host, holding what was written before,
    /// so it calls `saved` when asked to save.
    fn load_into(
        self,
        host: web_sys::HtmlDivElement,
        held: &[CommentBlock],
        saved: impl Fn() + 'static,
    ) {
        let held =
            serde_json::to_string(&held.iter().map(CommentBlockDTO::from).collect::<Vec<_>>())
                .unwrap_or_else(|_| "[]".to_owned());
        leptos::task::spawn_local(async move {
            if let Err(failed) = comment_editor_fetched().await {
                warn!("the comment editor could not be fetched: {failed:?}");
                return;
            }
            let changed: Closure<dyn Fn(bool)> =
                Closure::new(move |nothing: bool| _ = self.blank.try_set(nothing));
            let save: Closure<dyn Fn()> = Closure::new(saved);
            let mentioning: Closure<dyn Fn(Option<String>)> =
                Closure::new(move |typed: Option<String>| {
                    _ = self.highlighted.try_set(0);
                    _ = self.asked.try_set(typed);
                });
            let mention_key: Closure<dyn Fn(String) -> bool> =
                Closure::new(move |key: String| self.offered_by_key(&key));
            let made = CommentEditor::new(&host, &held, &changed, &save, &mentioning, &mention_key);
            self.blank.set(made.says_nothing());
            made.focus();
            self.editor.set_value(Some(Held {
                editor: made,
                _changed: changed,
                _save: save,
                _mentioning: mentioning,
                _mention_key: mention_key,
            }));
            self.ready.set(true);
        });
    }

    /// Lets go of the editor, once the composer is gone.
    fn destroy(self) {
        if let Some(held) = self.editor.try_update_value(Option::take).flatten() {
            held.editor.destroy();
        }
    }

    /// Whether there is nothing to save yet: the editor not made, or nothing written in it.
    fn not_to_be_saved(self) -> bool {
        !self.ready.get() || self.blank.get()
    }

    /// What is written, as blocks; nothing where nothing is, or where it cannot be read.
    fn written(self) -> Option<Vec<CommentBlock>> {
        let written = self.editor.with_value(|held| {
            held.as_ref()
                .filter(|held| !held.editor.says_nothing())
                .map(|held| held.editor.written())
        })?;
        match serde_json::from_str::<Vec<CommentBlockDTO>>(&written) {
            Ok(blocks) => Some(blocks.into_iter().map(CommentBlock::from).collect()),
            Err(failed) => {
                warn!("the comment written could not be read: {failed}");
                None
            }
        }
    }

    /// Does something to what is written, as making it bold, and goes back to writing.
    fn told(self, act: fn(&CommentEditor)) {
        self.editor.with_value(|held| {
            if let Some(held) = held {
                act(&held.editor);
                held.editor.focus();
            }
        });
    }

    fn focus(self) {
        self.editor.with_value(|held| {
            if let Some(held) = held {
                held.editor.focus();
            }
        });
    }

    /// Mentions someone where the "@" was typed.
    fn mention(self, someone: &Someone) {
        self.editor.with_value(|held| {
            if let Some(held) = held {
                let (kind, id) = someone.who.kind_and_id();
                held.editor.mention(kind, id, &someone.name);
            }
        });
    }

    /// Whether something is selected, which a link may be set on.
    fn any_selected(self) -> bool {
        self.editor.with_value(|held| {
            held.as_ref()
                .is_some_and(|held| held.editor.has_selection())
        })
    }

    /// Links what is selected to an address typed; whether the address was taken.
    fn linked(self, typed: &str) -> bool {
        self.editor.with_value(|held| {
            held.as_ref()
                .is_some_and(|held| held.editor.set_link(typed))
        })
    }

    /// Opens the field for a link's address, where something is selected to link.
    fn begin_link(self) {
        if self.any_selected() {
            self.linking.set(true);
        }
    }

    /// Closes the field for a link's address and goes back to writing.
    fn stop_linking(self) {
        self.linking.set(false);
        self.focus();
    }

    /// Moves through whom an "@" offers, chooses one, or puts the offer away, as a key asks;
    /// whether the key was taken, so the editor leaves it alone. With nobody offered, no key is taken.
    fn offered_by_key(self, key: &str) -> bool {
        let offered = self.offered.get_untracked();
        if offered.is_empty() {
            return false;
        }
        let last = offered.len() - 1;
        match key {
            "ArrowDown" => self
                .highlighted
                .update(|at| *at = crate::feedback::composer::below(*at, last)),
            "ArrowUp" => self
                .highlighted
                .update(|at| *at = crate::feedback::composer::above(*at, last)),
            "Enter" | "Tab" => self.mention(&offered[self.highlighted.get_untracked().min(last)]),
            "Escape" => self.asked.set(None),
            _ => return false,
        }

        true
    }
}

/// The one offered below another, from the last back to the first.
fn below(at: usize, last: usize) -> usize {
    if at >= last { 0 } else { at + 1 }
}

/// The one offered above another, from the first round to the last.
fn above(at: usize, last: usize) -> usize {
    if at == 0 { last } else { at - 1 }
}

/// The field the editor is made in, named for what is written, a comment or a remark.
fn comment_host(composer: Composer, host: NodeRef<html::Div>, kind: FeedbackKind) -> impl IntoView {
    let (label, placeholder) = match kind {
        FeedbackKind::Comment => ("feedback-your-comment", "feedback-your-comment-placeholder"),
        FeedbackKind::Remark => ("feedback-your-remark", "feedback-your-remark-placeholder"),
    };

    html::div()
        .node_ref(host)
        .class("comment-host")
        .attr("data-label", speech::said(label))
        .attr("data-placeholder", speech::said(placeholder))
        .attr("data-blank", move || composer.blank.get().to_string())
}

/// Whom an "@" offers to mention, under the field, the one keys would choose marked.
fn offering(composer: Composer) -> Option<impl IntoView> {
    let offered = composer.offered.get();
    let highlighted = composer.highlighted;

    (!offered.is_empty()).then(|| {
        html::ul()
            .class("mentioning")
            .role("listbox")
            .attr("aria-label", speech::said("feedback-mention-someone"))
            .child(
                offered
                    .into_iter()
                    .enumerate()
                    .map(|(at, someone)| {
                        let named = format!("@{}", someone.name);

                        html::li()
                            .role("option")
                            .class(("highlighted", move || highlighted.get() == at))
                            .attr("aria-selected", move || {
                                (highlighted.get() == at).to_string()
                            })
                            .on(ev::pointerdown, |event| event.prevent_default())
                            .on(ev::click, move |_| composer.mention(&someone))
                            .child(named)
                    })
                    .collect::<Vec<_>>(),
            )
    })
}

fn toolbar(composer: Composer) -> impl IntoView {
    let button = move |icon: Icon, label: &'static str, act: fn(&CommentEditor)| {
        html::button()
            .r#type("button")
            .attr("aria-label", speech::said(label))
            .attr("title", speech::said(label))
            .on(ev::pointerdown, |event| event.prevent_default())
            .on(ev::click, move |_| composer.told(act))
            .child(icons::mark(icon))
    };

    html::div()
        .class("composer-toolbar")
        .role("toolbar")
        .attr("aria-label", speech::said("formatting"))
        .child((
            button(Icon::Bold, "formatting-bold", CommentEditor::toggle_bold),
            button(
                Icon::Italic,
                "formatting-italic",
                CommentEditor::toggle_italic,
            ),
            html::button()
                .r#type("button")
                .attr("aria-label", speech::said("formatting-link"))
                .attr("title", speech::said("formatting-link"))
                .on(ev::pointerdown, |event| event.prevent_default())
                .on(ev::click, move |_| composer.begin_link())
                .child(icons::mark(Icon::Link)),
        ))
}

/// The field for a link's address, in place of the toolbar, linking what is selected in the comment.
/// An address without a scheme is taken as a web address, or as an email address if it looks like one.
fn link_field(composer: Composer) -> impl IntoView {
    let address = RwSignal::new(String::new());
    let refused = RwSignal::new(false);
    let typed = NodeRef::<html::Input>::new();
    typed.on_load(|input| _ = input.focus());

    html::form()
        .class("composer-linking")
        .on(ev::submit, move |event| {
            event.prevent_default();
            if address.with_untracked(|typed| composer.linked(typed)) {
                composer.stop_linking();
            } else {
                refused.set(true);
            }
        })
        .on(ev::keydown, move |event| {
            if event.key() == "Escape" {
                event.prevent_default();
                event.stop_propagation();
                composer.stop_linking();
            }
        })
        .child((
            html::input()
                .node_ref(typed)
                .r#type("text")
                .attr("inputmode", "url")
                .attr("aria-label", speech::said("formatting-link-address"))
                .attr("placeholder", speech::said("formatting-link-address"))
                .on(ev::input, move |event| {
                    address.set(event_target_value(&event))
                }),
            html::button()
                .r#type("submit")
                .child(speech::said("formatting-link-set")),
            move || {
                refused.get().then(|| {
                    html::p()
                        .class("refused")
                        .role("alert")
                        .child(speech::said("formatting-link-refused"))
                })
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn going_down_from_the_last_one_offered_comes_back_to_the_first() {
        // expect: down moves to the next one, and from the last to the first
        assert_eq!(below(0, 2), 1);
        assert_eq!(below(2, 2), 0);
    }

    #[test]
    fn going_up_from_the_first_one_offered_comes_round_to_the_last() {
        // expect: up moves to the one before, and from the first to the last
        assert_eq!(above(2, 2), 1);
        assert_eq!(above(0, 2), 2);
    }
}
