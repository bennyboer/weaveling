use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::comments::column::CommentsColumn;
use crate::comments::composer;
use crate::comments::composer::Composing;
use crate::comments::model::{About, Comment, CommentBlock, CommentId, Visibility};
use crate::comments::piece_shown;
use crate::comments::piece_shown::{LEAVING_FOR, SETTLED_BEFORE_LEAVING};
use crate::comments::service;
use crate::comments::thread;
use crate::readings;
use crate::shared::browser::route;
use crate::speech;

pub(super) fn notes(shown: Memo<Vec<Comment>>, column: CommentsColumn) -> impl IntoView {
    For(ForProps::builder()
        .each(move || shown.get())
        .key(|piece| piece.clone())
        .children(move |piece| Note::of(piece, column).view())
        .build())
}

/// A comment in the column: a draft of yours, or comments submitted, with who gave it and when;
/// your own may be changed and deleted, and what is given may be marked done.
#[derive(Clone, Copy)]
struct Note {
    piece: StoredValue<Comment>,
    column: CommentsColumn,
    deleting: Action<(), ()>,
    rewriting: Action<Vec<CommentBlock>, ()>,
    marking_done: Action<bool, ()>,
    changing_visibility: Action<Visibility, ()>,
    /// Whether it shows as done: at once when marked, back as it was if marking failed.
    shown_done: RwSignal<bool>,
    /// Whether it is leaving its list, once marked done or not done, before it moves to the other.
    leaving: RwSignal<bool>,
}

/// Deleting a comment of the column: given by a member, it goes into the trash and a toast tells it;
/// a draft, or a guest's, is gone for good.
fn deleting(piece: StoredValue<Comment>, column: CommentsColumn) -> Action<(), ()> {
    Action::new_local(move |_: &()| {
        let held = piece.get_value();

        async move {
            match service::delete(&held.id).await {
                Ok(()) if !held.draft && column.trashes() => column.trashed(held),
                Ok(()) => column.deleted(&held.id),
                Err(failure) => column.refused(failure),
            }
        }
    })
}

impl Note {
    fn of(piece: Comment, column: CommentsColumn) -> Self {
        let done = piece.done;
        let shown_done = RwSignal::new(done);
        let leaving = RwSignal::new(false);
        let piece = StoredValue::new(piece);
        let id = move || piece.with_value(|piece| piece.id.clone());

        Self {
            piece,
            column,
            deleting: crate::comments::column::note::deleting(piece, column),
            rewriting: Action::new_local(move |comment: &Vec<CommentBlock>| {
                let (id, comment) = (id(), comment.clone());

                async move {
                    match service::rewrite(&id, &comment).await {
                        Ok(rewritten) => column.rewritten(rewritten),
                        Err(failure) => column.refused(failure),
                    }
                }
            }),
            changing_visibility: Action::new_local(move |visibility: &Visibility| {
                let (id, visibility) = (id(), *visibility);

                async move {
                    match service::change_visibility(&id, visibility).await {
                        Ok(changed) => column.replaced(changed),
                        Err(failure) => column.refused(failure),
                    }
                }
            }),
            marking_done: Action::new_local(move |marked_done: &bool| {
                let (id, marked_done) = (id(), *marked_done);
                shown_done.set(marked_done);

                async move {
                    match service::mark_done(&id, marked_done).await {
                        Ok(marked) => {
                            _ = set_timeout(
                                move || _ = leaving.try_set(true),
                                SETTLED_BEFORE_LEAVING,
                            );
                            _ = set_timeout(
                                move || column.replaced(marked),
                                SETTLED_BEFORE_LEAVING + LEAVING_FOR,
                            );
                        }
                        Err(failure) => {
                            shown_done.set(done);
                            column.refused(failure);
                        }
                    }
                }
            }),
            shown_done,
            leaving,
        }
    }

    fn id(self) -> CommentId {
        self.piece.with_value(|piece| piece.id.clone())
    }

    /// Whether it was submitted, rather than a draft.
    fn given(self) -> bool {
        self.piece.with_value(|piece| !piece.draft)
    }

    fn for_the_readers(self) -> bool {
        self.piece
            .with_value(|piece| piece.visibility == Visibility::Readers)
    }

    fn only_me(self) -> bool {
        self.piece
            .with_value(|piece| piece.visibility == Visibility::Private)
    }

    fn yours(self) -> bool {
        self.piece.with_value(|piece| piece.by_you)
    }

    /// Whether it lies in the trash, kept in its place only for the replies on it.
    fn in_the_trash(self) -> bool {
        self.piece.with_value(|piece| piece.in_the_trash)
    }

    fn view(self) -> impl IntoView {
        let being_changed = Memo::new(move |_| self.column.being_changed(&self.id()));
        let (draft, for_the_readers) = (!self.given(), self.for_the_readers());

        self.piece.with_value(|piece| {
            html::article()
                .class("note")
                .class(("draft", draft))
                .class(("for-the-readers", for_the_readers))
                .class(("only-me", self.only_me()))
                .class(("leaving", move || self.leaving.get()))
                .attr("data-comments", piece.id.to_string())
                .child((
                    (!draft).then(|| piece_shown::who(piece)),
                    draft.then(|| piece_shown::seen_mark(piece_shown::SeenBy::of(piece))),
                    about_shown(&piece.about, self.column),
                    move || match being_changed.get() {
                        true => self.rewritten().into_any(),
                        false => self.shown().into_any(),
                    },
                    (!draft).then(|| self.thread()),
                ))
        })
    }

    /// Its comment open to be changed, in place of what it says.
    fn rewritten(self) -> impl IntoView {
        let held = self.piece.with_value(|piece| piece.text.clone());

        composer::composer(Composing {
            held,
            saved_as: "comments-save-draft",
            saving: self.rewriting.pending().into(),
            save: move |comment| _ = self.rewriting.dispatch(comment),
            cancel: move || self.column.stop_writing(),
            told_before_saving: (),
        })
    }

    /// What it says, and under it what may be done with it.
    fn shown(self) -> impl IntoView {
        let said = self
            .piece
            .with_value(|piece| crate::comments::comment_shown::said(&piece.text, piece.erased));

        if self.in_the_trash() {
            return said.into_any();
        }

        (
            said,
            Some(html::div().class("note-foot").child((
                self.yours().then(|| self.your_actions()),
                self.seen_by_changed(),
                (self.given() && !self.yours()).then_some(move || {
                    self.column.allowed.deleting.get().then(|| {
                        html::div()
                            .class("note-actions")
                            .child(self.deleting_given())
                    })
                }),
                self.links(),
                self.done_mark(),
            ))),
        )
            .into_any()
    }

    /// Changing and deleting a piece of yours; a draft goes at once, what was given only once asked.
    fn your_actions(self) -> impl IntoView {
        let (change, delete) = match self.given() {
            false => ("comments-change-draft", "comments-delete-draft"),
            true => ("comments-change-comment", "comments-delete-comment"),
        };

        html::div().class("note-actions").child((
            html::button()
                .r#type("button")
                .attr("aria-label", speech::said(change))
                .on(ev::click, move |_| self.column.change(self.id()))
                .child(speech::said("comments-change")),
            match self.given() {
                true => self.deleting_given().into_any(),
                false => html::button()
                    .r#type("button")
                    .attr("aria-label", speech::said(delete))
                    .disabled(move || self.deleting.pending().get())
                    .on(ev::click, move |_| _ = self.deleting.dispatch(()))
                    .child(speech::said("comments-delete"))
                    .into_any(),
            },
        ))
    }

    /// Who sees a piece of yours, changed in place by a member; a guest's is always seen by them and the members.
    fn seen_by_changed(self) -> Option<impl IntoView> {
        (self.yours() && self.column.allowed.seeing_others).then(|| {
            self.piece.with_value(|piece| {
                crate::comments::seen_by::changed(
                    piece.visibility,
                    self.column.writing_for_the_readers,
                    piece.replied_to_by_others,
                    self.changing_visibility,
                )
            })
        })
    }

    /// Deleting a comment given: a member's goes into the trash at once, a guest's for good once asked.
    fn deleting_given(self) -> impl IntoView {
        if self.column.trashes() {
            return piece_shown::trashing_given("comments-delete-comment", self.deleting)
                .into_any();
        }
        let asked = self.piece.with_value(piece_shown::deleting_asked_of);

        piece_shown::deleting_given(&asked, "comments-delete-comment", self.deleting).into_any()
    }

    /// What leads to its own page, where it was given in a project.
    fn links(self) -> Option<impl IntoView> {
        let project = self.column.project.get_value()?;

        self.given()
            .then(|| piece_shown::piece_links(route::comment(&project, &self.id()), true))
    }

    /// Its mark done, on what was given; a guest finds none on the comments for the readers.
    fn done_mark(self) -> Option<impl IntoView> {
        let allowed = self.column.allowed;
        let done = self.piece.with_value(|piece| piece.done);

        (self.given() && (!self.for_the_readers() || allowed.seeing_others)).then(|| {
            piece_shown::done_mark(done, self.shown_done, self.marking_done, allowed.marking)
        })
    }

    /// The replies to what was given.
    fn thread(self) -> impl IntoView {
        let read_by_guests = self.piece.with_value(|piece| {
            thread::ReadByGuests::of(piece, !self.column.allowed.seeing_others)
        });
        let replies = self.piece.with_value(|piece| piece.replies);

        thread::thread(self.id(), replies, read_by_guests)
    }
}

/// What a comment is about, as a link to that place in the copy; nothing for one on the live work,
/// which a copy's column never holds.
/// Where the comments lies over the text, it is put away so the place can be seen.
pub(super) fn about_shown(about: &About, column: CommentsColumn) -> Option<impl IntoView + use<>> {
    let (_, place) = about.in_reading_copy()?;
    let pointed = place.clone();

    Some(
        html::button()
            .r#type("button")
            .class("about")
            .attr("title", speech::said("comments-show-in-the-text"))
            .on(ev::click, move |_| {
                if readings::view::lying_over_the_text() {
                    column.drawer.close();
                }
                readings::pointing::point_at(&pointed);
            })
            .child(piece_shown::what_about(place, column.work)),
    )
}
