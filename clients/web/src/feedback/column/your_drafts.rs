use fluent_bundle::FluentArgs;
use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};

use crate::dialog;
use crate::feedback::column::FeedbackColumn;
use crate::feedback::column::note;
use crate::feedback::model::{Feedback, FeedbackKind};
use crate::speech;

/// What the button that submits your drafts says: how many comments, how many remarks, or both.
fn submitted_said(drafts: &[Feedback]) -> String {
    let remarks = drafts
        .iter()
        .filter(|draft| draft.kind == FeedbackKind::Remark)
        .count();
    let comments = drafts.len() - remarks;

    match (comments, remarks) {
        (_, 0) => crate::feedback::column::counted("feedback-submit", comments),
        (0, _) => crate::feedback::column::counted("feedback-submit-remarks", remarks),
        _ => {
            let mut args = FluentArgs::new();
            args.set("comments", comments);
            args.set("remarks", remarks);

            speech::say_with_args("feedback-submit-both", &args)
        }
    }
}

fn any_remark(drafts: &[Feedback]) -> bool {
    drafts
        .iter()
        .any(|draft| draft.kind == FeedbackKind::Remark)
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
                    speech::say_about(
                        "feedback-your-drafts",
                        "count",
                        &drafts.with(Vec::len).to_string(),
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
                speech::say(match drafts.with(|drafts| any_remark(drafts)) {
                    true => "feedback-submit-hint-remarks",
                    false => "feedback-submit-hint",
                })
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
            move || {
                let comments = drafts.with(|drafts| {
                    drafts
                        .iter()
                        .filter(|piece| piece.kind == FeedbackKind::Comment)
                        .count()
                });

                (comments > 0).then(|| {
                    html::p().child(crate::feedback::column::counted(
                        "feedback-submit-fate",
                        comments,
                    ))
                })
            },
            move || {
                drafts
                    .with(|drafts| any_remark(drafts))
                    .then(|| html::p().child(speech::said("feedback-submit-fate-remarks")))
            },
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
