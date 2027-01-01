use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};

use crate::feedback::column::FeedbackColumn;
use crate::feedback::column::note;
use crate::feedback::model::{Feedback, Visibility};
use crate::shared::components::dialog;
use crate::speech;

/// What the button that submits your drafts says: how many comments, whoever sees them.
fn submitted_said(drafts: &[Feedback]) -> String {
    speech::say_with("feedback-submit", &[("count", drafts.len().into())])
}

/// How many of your drafts are seen by those the kind names once submitted.
fn counted(drafts: &[Feedback], visibility: Visibility) -> usize {
    drafts
        .iter()
        .filter(|draft| draft.visibility == visibility)
        .count()
}

/// Your drafts in a dashed box, with the button that submits them all together.
pub(super) fn your_drafts(column: FeedbackColumn) -> impl IntoView {
    let drafts = column.drafts();
    let asking = RwSignal::new(false);

    html::section()
        .class("drafts")
        .attr("aria-label", speech::said("feedback-your-drafts-named"))
        .child((
            html::div().class("drafts-head").child((
                html::b().child(move || {
                    speech::say_with(
                        "feedback-your-drafts",
                        &[("count", drafts.with(Vec::len).to_string().into())],
                    )
                }),
                html::span()
                    .class("hint")
                    .child(speech::said("feedback-drafts-only-you")),
            )),
            note::notes(drafts, column),
            html::button()
                .r#type("button")
                .class("submit")
                .disabled(move || column.submitting())
                .on(ev::click, move |_| asking.set(true))
                .child(move || drafts.with(|drafts| submitted_said(drafts))),
            html::p().class("hint").child(move || {
                speech::say(
                    match drafts.with(|drafts| counted(drafts, Visibility::Readers)) {
                        0 => "feedback-submit-hint",
                        _ => "feedback-submit-hint-readers",
                    },
                )
            }),
            move || {
                asking.get().then(|| {
                    view! { <Portal>{submitting_asked(column, asking)}</Portal> }
                })
            },
        ))
}

/// Asks before your drafts are submitted, as once submitted everyone in the project sees them.
fn submitting_asked(column: FeedbackColumn, asking: RwSignal<bool>) -> impl IntoView {
    let drafts = column.drafts();
    let close = move || asking.set(false);

    dialog::modal(
        Signal::derive(speech::said("feedback-submit-asked")),
        "submit-feedback",
        close,
        (
            move || fate(drafts, Visibility::Members, "feedback-submit-fate"),
            move || fate(drafts, Visibility::Readers, "feedback-submit-fate-readers"),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| close())
                    .child(speech::said("feedback-submit-cancel")),
                html::button()
                    .r#type("button")
                    .class("primary")
                    .on(ev::click, move |_| {
                        close();
                        column.submit();
                    })
                    .child(move || drafts.with(|drafts| submitted_said(drafts))),
            )),
        ),
    )
}

/// What becomes of your drafts seen by those the kind names, counted, where there are any.
fn fate(
    drafts: Memo<Vec<Feedback>>,
    visibility: Visibility,
    said: &'static str,
) -> Option<impl IntoView> {
    let count = drafts.with(|drafts| counted(drafts, visibility));

    (count > 0).then(|| html::p().child(speech::say_with(said, &[("count", count.into())])))
}
