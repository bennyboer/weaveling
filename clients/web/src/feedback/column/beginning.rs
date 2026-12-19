use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::column::FeedbackColumn;
use crate::feedback::column::note;
use crate::feedback::composer;
use crate::feedback::composer::Composing;
use crate::feedback::model::{About, CommentBlock, FeedbackKind};
use crate::feedback::piece_shown;
use crate::feedback::service;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// What begins feedback on the whole copy: a comment, and beside it a remark for whoever may leave one.
pub(super) fn on_the_whole(column: FeedbackColumn) -> impl IntoView {
    move || match column.remarking.get() {
        false => html::button()
            .r#type("button")
            .class("comment-on")
            .on(ev::click, move |_| {
                column.begin_on_the_whole(FeedbackKind::Comment)
            })
            .child((
                icons::mark(Icon::Comment),
                html::span().child(speech::said("feedback-comment-on-whole")),
            ))
            .into_any(),
        true => html::div()
            .class("on-the-whole")
            .child((
                html::span()
                    .class("hint")
                    .child(speech::said("feedback-on-whole")),
                html::div().class("both").child((
                    beginning_on_the_whole(column, FeedbackKind::Comment),
                    beginning_on_the_whole(column, FeedbackKind::Remark),
                )),
            ))
            .into_any(),
    }
}

/// What begins a comment or a remark on the whole copy, beside the other.
fn beginning_on_the_whole(column: FeedbackColumn, kind: FeedbackKind) -> impl IntoView {
    let (class, named, icon, said) = match kind {
        FeedbackKind::Comment => (
            "comment-on",
            "feedback-comment-on-whole",
            Icon::Comment,
            "feedback-comment-on-passage",
        ),
        FeedbackKind::Remark => (
            "comment-on remark",
            "feedback-remark-on-whole",
            Icon::Remark,
            "feedback-remark-on-passage",
        ),
    };

    html::button()
        .r#type("button")
        .class(class)
        .attr("aria-label", speech::said(named))
        .on(ev::click, move |_| column.begin_on_the_whole(kind))
        .child((icons::mark(icon), html::span().child(speech::said(said))))
}

/// A draft being started, about what it says above the field; a remark says who will read it.
pub(super) fn a_new_draft(
    about: About,
    kind: FeedbackKind,
    column: FeedbackColumn,
) -> impl IntoView {
    let shown_about = note::about_shown(&about, column);
    let about = StoredValue::new(about);
    let drafting = Action::new_local(move |comment: &Vec<CommentBlock>| {
        let (about, comment) = (about.get_value(), comment.clone());

        async move {
            match service::draft(&about, kind, &comment).await {
                Ok(drafted) => column.drafted(drafted),
                Err(failure) => column.refused(failure),
            }
        }
    });
    let remark = kind == FeedbackKind::Remark;

    html::section()
        .class("note draft writing")
        .class(("remark", remark))
        .attr(
            "aria-label",
            speech::said(match remark {
                true => "feedback-new-remark",
                false => "feedback-new-draft",
            }),
        )
        .child((
            remark.then(piece_shown::remark_mark),
            shown_about,
            remark.then(|| {
                html::p()
                    .class("hint")
                    .child(speech::said("feedback-remark-for-every-reader"))
            }),
            composer::composer(Composing {
                held: Vec::new(),
                kind,
                saved_as: "feedback-save-draft",
                saving: drafting.pending().into(),
                save: move |comment| _ = drafting.dispatch(comment),
                cancel: move || column.stop_writing(),
                told_before_saving: (),
            }),
        ))
}
