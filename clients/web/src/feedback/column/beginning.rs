use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::column::FeedbackColumn;
use crate::feedback::column::note;
use crate::feedback::composer;
use crate::feedback::composer::Composing;
use crate::feedback::model::{About, CommentBlock, FeedbackKind};
use crate::feedback::service;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// What begins a comment on the whole copy.
pub(super) fn on_the_whole(column: FeedbackColumn) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("comment-on")
        .on(ev::click, move |_| column.begin_on_the_whole())
        .child((
            icons::mark(Icon::Comment),
            html::span().child(speech::said("feedback-comment-on-whole")),
        ))
}

/// A draft being started, about what it says above the field; whoever may write for the readers chooses who sees it.
pub(super) fn a_new_draft(about: About, column: FeedbackColumn) -> impl IntoView {
    let shown_about = note::about_shown(&about, column);
    let about = StoredValue::new(about);
    let kind = RwSignal::new(FeedbackKind::Comment);
    let drafting = Action::new_local(move |comment: &Vec<CommentBlock>| {
        let (about, comment, kind) = (about.get_value(), comment.clone(), kind.get_untracked());

        async move {
            match service::draft(&about, kind, &comment).await {
                Ok(drafted) => column.drafted(drafted),
                Err(failure) => column.refused(failure),
            }
        }
    });

    html::section()
        .class("note draft writing")
        .class(("remark", move || kind.get() == FeedbackKind::Remark))
        .attr("aria-label", speech::said("feedback-new-draft"))
        .child((
            shown_about,
            move || {
                column
                    .remarking
                    .get()
                    .then(|| crate::feedback::seen_by::chosen(kind))
            },
            composer::composer(Composing {
                held: Vec::new(),
                saved_as: "feedback-save-draft",
                saving: drafting.pending().into(),
                save: move |comment| _ = drafting.dispatch(comment),
                cancel: move || column.stop_writing(),
                told_before_saving: (),
            }),
        ))
}
