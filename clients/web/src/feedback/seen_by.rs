use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::feedback::model::FeedbackKind;
use crate::speech;

/// Who will see a comment being begun, chosen by whoever may write for the readers: the members, as they see every comment,
/// or the readers too, which it says once chosen.
pub(crate) fn chosen(kind: RwSignal<FeedbackKind>) -> impl IntoView {
    let choice = move |shown: FeedbackKind, said: &'static str| {
        crate::shared::components::button_group::group_button(
            Signal::derive(move || kind.get() == shown),
            move || kind.set(shown),
            speech::said(said),
            None,
        )
    };

    html::div().class("seen-by").child((
        html::span()
            .class("label")
            .child(speech::said("feedback-seen-by")),
        crate::shared::components::button_group::button_group(
            speech::said("feedback-seen-by"),
            (
                choice(FeedbackKind::Comment, "feedback-seen-by-members"),
                choice(FeedbackKind::Remark, "feedback-seen-by-readers"),
            ),
        ),
        move || {
            (kind.get() == FeedbackKind::Remark).then(|| {
                html::p()
                    .class("hint")
                    .child(speech::said("feedback-seen-by-readers-hint"))
            })
        },
    ))
}
