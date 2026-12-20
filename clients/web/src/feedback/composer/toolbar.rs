use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::composer::Composer;
use crate::feedback::composer::editor::CommentEditor;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

pub(super) fn toolbar(composer: Composer) -> impl IntoView {
    let button = move |icon: Icon, label: &'static str, act: fn(&CommentEditor)| {
        html::button()
            .r#type("button")
            .attr("aria-label", speech::said(label))
            .attr("title", speech::said(label))
            .on(ev::pointerdown, |event| event.prevent_default())
            .on(ev::click, move |_| composer.apply(act))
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
pub(super) fn link_field(composer: Composer) -> impl IntoView {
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
