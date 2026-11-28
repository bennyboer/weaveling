use std::collections::HashMap;

use leptos::prelude::*;
use leptos::{IntoView, html};
use leptos_router::hooks;

use crate::feedback::column;
use crate::feedback::column::Allowed;
use crate::feedback::followed::FollowedFeedback;
use crate::feedback::mentioning::Mentionable;
use crate::feedback::model::{Feedback, FeedbackId};
use crate::feedback::service;
use crate::feedback::thread;
use crate::feedback::view;
use crate::icons;
use crate::icons::Icon;
use crate::readings::model::Book;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::route;
use crate::speech;

/// What the page holds of its piece: nothing yet, the piece, or word that it is not there for whoever looks.
#[derive(Clone, PartialEq)]
enum Held {
    Asking,
    Shown(Box<Feedback>),
    NotThere,
}

/// One piece of feedback on a page of its own, so it can be linked to and shared:
/// shown as the feedback view shows it, with its thread open, and kept as it changes for as long as it is open.
pub fn feedback_piece(project: String, piece: FeedbackId) -> impl IntoView {
    provide_context(thread::Threads::here());
    let id = route::project_id(&project);
    Mentionable::provided_for(&id);
    let held = RwSignal::new(Held::Asking);
    let copies = view::copies_listed(&id);
    let book = RwSignal::new(None::<Book>);
    view::read_into(&id, book);
    let allowed = Allowed::in_project(&project);
    asked_for(piece.clone(), held);
    followed_as_it_changes(piece, held);

    html::div()
        .class("column feedback-view feedback-piece")
        .child((
            html::a()
                .class("back")
                .href(route::feedback(&project))
                .child((
                    icons::mark(Icon::Back),
                    html::span().child(speech::said("feedback-all")),
                )),
            move || match held.get() {
                Held::Asking => ().into_any(),
                Held::NotThere => html::p()
                    .class("nothing-yet")
                    .child(speech::said("feedback-piece-not-there"))
                    .into_any(),
                Held::Shown(piece) => {
                    the_piece(*piece, held, copies, book, allowed, project.clone()).into_any()
                }
            },
        ))
}

/// Asks for the piece as whoever looks finds it; one not there for them, or not any more, says so.
fn asked_for(piece: FeedbackId, held: RwSignal<Held>) {
    leptos::task::spawn_local(async move {
        let found = service::pieces(std::slice::from_ref(&piece)).await;
        _ = held.try_set(match found.map(|found| found.into_iter().next()) {
            Ok(Some(piece)) => Held::Shown(Box::new(piece)),
            _ => Held::NotThere,
        });
    });
}

/// Asks for the piece again when it is heard to change, and says it is not there once it is heard to go.
fn followed_as_it_changes(piece: FeedbackId, held: RwSignal<Held>) {
    let followed = expect_context::<FollowedFeedback>();
    Effect::new(move |heard_before: Option<()>| {
        let heard = followed.heard();
        if heard_before.is_none() {
            return;
        }
        if heard.is_gone(&piece) {
            held.set(Held::NotThere);
        } else if heard.missed || heard.changed_on_the_work().contains(&piece) {
            asked_for(piece.clone(), held);
        }
    });
}

/// The piece itself: who gave it and when, what it is about and where it opens, what it says,
/// its done mark and its deletion for whoever may, and its thread, open.
fn the_piece(
    piece: Feedback,
    held: RwSignal<Held>,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    book: RwSignal<Option<Book>>,
    allowed: Allowed,
    project: String,
) -> impl IntoView {
    let done = piece.done;
    let shown_done = RwSignal::new(done);
    let marking_done = Action::new_local({
        let id = piece.id.clone();

        move |marked_done: &bool| {
            let id = id.clone();
            let marked_done = *marked_done;
            shown_done.set(marked_done);

            async move {
                match service::mark_done(&id, marked_done).await {
                    Ok(marked) => _ = held.try_set(Held::Shown(Box::new(marked))),
                    Err(_) => _ = shown_done.try_set(done),
                }
            }
        }
    });
    let navigate = hooks::use_navigate();
    let all_feedback = route::feedback(&project);
    let deleting = Action::new_local({
        let id = piece.id.clone();

        move |_: &()| {
            let id = id.clone();
            let navigate = navigate.clone();
            let all_feedback = all_feedback.clone();

            async move {
                if service::delete(&id).await.is_ok() {
                    navigate(&all_feedback, Default::default());
                }
            }
        }
    });
    let yours = piece.by_you;
    let asked = column::deleting_asked_of(&piece);
    let (about, said_on, opened) = view::told_of(&piece, &project, copies, book);

    html::div().class("feedback-list").child(
        html::article().class("note").child((
            html::div()
                .class("meta")
                .child((column::who(&piece), about)),
            said_on,
            html::div()
                .class("comment")
                .child(column::comment(&piece.comment)),
            html::div().class("note-foot").child((
                opened,
                column::piece_links(route::feedback_piece(&project, &piece.id), false),
                move || {
                    (yours || allowed.deleting.get()).then(|| {
                        column::deleting_given(&asked, "feedback-delete-comment", deleting)
                    })
                },
                column::done_mark(done, shown_done, marking_done, allowed.marking),
            )),
            thread::thread_opened(piece.id.clone(), piece.replies),
        )),
    )
}
