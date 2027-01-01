use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};

use crate::comments::column::CommentsColumn;
use crate::comments::column::note;
use crate::comments::model::{Comment, Visibility};
use crate::shared::components::dialog;
use crate::speech;

/// What the button that submits your drafts says: how many comments, whoever sees them.
fn submitted_said(drafts: &[Comment]) -> String {
    speech::say_with("comments-submit", &[("count", drafts.len().into())])
}

/// How many of your drafts are seen by those the kind names once submitted.
fn counted(drafts: &[Comment], visibility: Visibility) -> usize {
    drafts
        .iter()
        .filter(|draft| draft.visibility == visibility)
        .count()
}

/// Your drafts in a dashed box, with the button that submits them all together.
pub(super) fn your_drafts(column: CommentsColumn) -> impl IntoView {
    let drafts = column.drafts();
    let asking = RwSignal::new(false);

    html::section()
        .class("drafts")
        .attr("aria-label", speech::said("comments-your-drafts-named"))
        .child((
            html::div().class("drafts-head").child((
                html::b().child(move || {
                    speech::say_with(
                        "comments-your-drafts",
                        &[("count", drafts.with(Vec::len).to_string().into())],
                    )
                }),
                html::span()
                    .class("hint")
                    .child(speech::said("comments-drafts-only-you")),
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
                        0 => "comments-submit-hint",
                        _ => "comments-submit-hint-readers",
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
fn submitting_asked(column: CommentsColumn, asking: RwSignal<bool>) -> impl IntoView {
    let drafts = column.drafts();
    let close = move || asking.set(false);

    dialog::modal(
        Signal::derive(speech::said("comments-submit-asked")),
        "submit-comments",
        close,
        (
            move || fate(drafts, Visibility::Members, "comments-submit-fate"),
            move || fate(drafts, Visibility::Readers, "comments-submit-fate-readers"),
            move || fate(drafts, Visibility::Private, "comments-submit-fate-only-me"),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| close())
                    .child(speech::said("comments-submit-cancel")),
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
    drafts: Memo<Vec<Comment>>,
    visibility: Visibility,
    said: &'static str,
) -> Option<impl IntoView> {
    let count = drafts.with(|drafts| counted(drafts, visibility));

    (count > 0).then(|| html::p().child(speech::say_with(said, &[("count", count.into())])))
}
