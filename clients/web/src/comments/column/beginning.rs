use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::comments::column::CommentsColumn;
use crate::comments::column::note;
use crate::comments::composer;
use crate::comments::composer::Composing;
use crate::comments::model::{About, CommentBlock, Visibility};
use crate::comments::service;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// What begins a comment on the whole copy.
pub(super) fn on_the_whole(column: CommentsColumn) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("comment-on")
        .on(ev::click, move |_| column.begin_on_the_whole())
        .child((
            icons::mark(Icon::Comment),
            html::span().child(speech::said("comments-comment-on-whole")),
        ))
}

/// A draft being started, about what it says above the field; a member chooses who sees it, a guest does not.
pub(super) fn a_new_draft(about: About, column: CommentsColumn) -> impl IntoView {
    let shown_about = note::about_shown(&about, column);
    let about = StoredValue::new(about);
    let visibility = RwSignal::new(Visibility::Members);
    let drafting = Action::new_local(move |comment: &Vec<CommentBlock>| {
        let (about, comment, visibility) = (
            about.get_value(),
            comment.clone(),
            visibility.get_untracked(),
        );

        async move {
            match service::draft(&about, visibility, &comment).await {
                Ok(drafted) => column.drafted(drafted),
                Err(failure) => column.refused(failure),
            }
        }
    });

    html::section()
        .class("note draft writing")
        .class(("for-the-readers", move || {
            visibility.get() == Visibility::Readers
        }))
        .class(("only-me", move || visibility.get() == Visibility::Private))
        .attr("aria-label", speech::said("comments-new-draft"))
        .child((
            shown_about,
            column.allowed.seeing_others.then(|| {
                crate::comments::seen_by::chosen(visibility, column.writing_for_the_readers)
            }),
            composer::composer(Composing {
                held: Vec::new(),
                saved_as: "comments-save-draft",
                saving: drafting.pending().into(),
                save: move |comment| _ = drafting.dispatch(comment),
                cancel: move || column.stop_writing(),
                told_before_saving: (),
            }),
        ))
}
