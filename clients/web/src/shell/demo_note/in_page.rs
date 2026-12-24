use leptos::html::Button;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// Where Weaveling itself is, for real work.
/// It opens in a tab of its own, as leaving this one would lose the demo's work.
const WEAVELING: &str = "https://weaveling.de";

thread_local! {
    static FOLDED: ArcRwSignal<bool> = ArcRwSignal::new(false);
}

/// Tells that this is the demo: its work stays only in this tab and is lost on a reload.
/// It is a band above the masthead that folds into a badge beside the wordmark, and the badge opens it again.
/// It stays folded from page to page, but a reload opens it again, as a reload starts the demo afresh.
#[derive(Clone)]
pub struct DemoNote {
    folded: ArcRwSignal<bool>,
    hide: NodeRef<Button>,
    badge: NodeRef<Button>,
    masthead: Option<Owner>,
}

impl DemoNote {
    pub fn here() -> Self {
        Self {
            folded: FOLDED.with(ArcRwSignal::clone),
            hide: NodeRef::new(),
            badge: NodeRef::new(),
            masthead: Owner::current(),
        }
    }

    pub fn band(self) -> impl IntoView {
        let folded = self.folded.clone();

        move || {
            let note = self.clone();
            (!folded.get()).then(move || {
                html::aside()
                    .class("demo-note")
                    .attr("aria-label", speech::said("demo-note-label"))
                    .child((
                        icons::mark(Icon::Info),
                        html::p().child((
                            html::strong().child(speech::said("demo-note-title")),
                            " ",
                            speech::said("demo-note"),
                            " ",
                            html::a()
                                .href(WEAVELING)
                                .attr("target", "_blank")
                                .attr("rel", "noopener")
                                .child(speech::said("demo-note-link")),
                        )),
                        html::button()
                            .node_ref(note.hide)
                            .r#type("button")
                            .on(ev::click, move |_| note.folded_into(note.badge))
                            .child(speech::said("demo-note-hide")),
                    ))
            })
        }
    }

    pub fn badge(self) -> impl IntoView {
        let folded = self.folded.clone();

        move || {
            let note = self.clone();
            folded.get().then(move || {
                html::button()
                    .node_ref(note.badge)
                    .r#type("button")
                    .class("demo-badge")
                    .attr("aria-label", speech::said("demo-note-show"))
                    .on(ev::click, move |_| note.unfolded_into(note.hide))
                    .child(speech::said("demo-note-title"))
            })
        }
    }

    fn folded_into(&self, focused: NodeRef<Button>) {
        self.folded.set(true);
        self.focus_once_shown(focused);
    }

    fn unfolded_into(&self, focused: NodeRef<Button>) {
        self.folded.set(false);
        self.focus_once_shown(focused);
    }

    /// Focuses the button once it is drawn, on the next frame.
    /// The frame is asked for under the masthead, as the band or the badge that was clicked is gone by then,
    /// and a frame asked for under it would be cancelled with it.
    fn focus_once_shown(&self, focused: NodeRef<Button>) {
        let asked = move || {
            let _ = request_animation_frame(move || {
                if let Some(button) = focused.get_untracked() {
                    let _ = button.focus();
                }
            });
        };
        match &self.masthead {
            Some(masthead) => masthead.with(asked),
            None => asked(),
        }
    }
}
