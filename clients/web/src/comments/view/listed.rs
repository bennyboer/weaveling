use std::collections::HashSet;

use leptos::prelude::*;
use time::OffsetDateTime;

use crate::comments::followed;
use crate::comments::followed::Heard;
use crate::comments::model::{Comment, CommentId};
use crate::comments::service;
use crate::comments::service::PageAsked;
use crate::comments::view::chosen::{Chosen, Showing};
use crate::shared::browser::moment;

/// Which pieces are asked for: the first page, as what is shown was asked for anew;
/// as many as are shown, as the comments given changed meanwhile; or the next page after them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Paged {
    Afresh,
    Again,
    More,
}

/// How many pieces a page of the comments view holds.
pub(super) const A_PAGE: usize = 50;

/// The pieces the view lists, a page at a time, and what it tells about them:
/// whether there are more, whether any were given at all, and which were given since they were listed.
#[derive(Clone, Copy)]
pub(super) struct Listed {
    pub(super) pieces: RwSignal<Vec<Comment>>,
    pub(super) more: RwSignal<bool>,
    pub(super) loaded: RwSignal<bool>,
    pub(super) listed_at: StoredValue<OffsetDateTime>,
    pub(super) given_since: RwSignal<HashSet<CommentId>>,
    pub(super) none_at_all: RwSignal<bool>,
}

impl Listed {
    pub(super) fn new() -> Self {
        Self {
            pieces: RwSignal::new(Vec::new()),
            more: RwSignal::new(false),
            loaded: RwSignal::new(false),
            listed_at: StoredValue::new(moment::now()),
            given_since: RwSignal::new(HashSet::new()),
            none_at_all: RwSignal::new(false),
        }
    }

    /// Asks for the pieces chosen, as `paged` says, and takes them in once told.
    /// What is asked is read at once, when the page is asked for.
    pub(super) fn page(self, chosen: Chosen, paged: Paged) -> impl Future<Output = ()> + use<> {
        let going_on = paged == Paged::More;
        let after = going_on
            .then(|| {
                self.pieces
                    .with_untracked(|pieces| pieces.last().map(|piece| piece.id.clone()))
            })
            .flatten();
        let limit =
            crate::comments::view::listed::asked_up_to(paged, self.pieces.with_untracked(Vec::len));
        let status = chosen.showing.get_untracked().status();
        let seen_by = chosen.seen_by();
        let asked = untrack(|| chosen.asked());
        let everything = chosen.everything();
        let order = chosen.order();
        let listed = moment::now();

        async move {
            let Ok(found) = service::page_in(PageAsked {
                asked: &asked,
                status,
                seen_by,
                order,
                after: after.as_ref(),
                at_most: limit,
            })
            .await
            else {
                return;
            };
            let nothing_shown = !going_on && found.is_empty();
            let none_given = nothing_shown
                && ((status.is_none() && seen_by.is_none() && asked == everything)
                    || service::page_in(PageAsked {
                        asked: &everything,
                        status: None,
                        seen_by: None,
                        order,
                        after: None,
                        at_most: 1,
                    })
                    .await
                    .is_ok_and(|any| any.is_empty()));
            _ = self.none_at_all.try_set(none_given);
            _ = self.more.try_set(found.len() == limit);
            if !going_on {
                self.listed_at.set_value(listed);
                _ = self.given_since.try_set(HashSet::new());
            }
            _ = self.pieces.try_update(|pieces| {
                if !going_on {
                    pieces.clear();
                }
                pieces.extend(found);
            });
            _ = self.loaded.try_set(true);
        }
    }

    /// Drops the pieces heard to have gone.
    pub(super) fn forget_gone(self, heard: &Heard) {
        let any_gone = self
            .pieces
            .with_untracked(|pieces| pieces.iter().any(|piece| heard.is_gone(&piece.id)));
        if any_gone {
            self.pieces
                .update(|pieces| pieces.retain(|piece| !heard.is_gone(&piece.id)));
        }
    }

    /// Asks for the pieces heard to have changed: those listed take their new form, or leave where no longer shown,
    /// and those given elsewhere since the list was read are counted.
    pub(super) async fn take_in(self, changed: Vec<CommentId>, showing: RwSignal<Showing>) {
        let Ok(found) = service::pieces(&changed).await else {
            return;
        };
        let (shown, elsewhere): (Vec<_>, Vec<_>) = found.into_iter().partition(|piece| {
            self.pieces
                .with_untracked(|pieces| pieces.iter().any(|one| one.id == piece.id))
        });
        let newly_given =
            crate::comments::view::listed::given_since(&elsewhere, self.listed_at.get_value());
        _ = self
            .given_since
            .try_update(|given_since| given_since.extend(newly_given));
        let showing = showing.get_untracked();
        _ = self.pieces.try_update(|pieces| {
            followed::taken_in(pieces, &changed, shown, false);
            pieces.retain(|piece| showing.holds(piece));
        });
    }

    /// A piece marked done or not done: it leaves the list where it goes, else takes its new form.
    pub(super) fn marked(self, marked: Comment, goes: bool) {
        _ = self
            .pieces
            .try_update(|pieces| crate::comments::view::listed::marked_in(pieces, marked, goes));
    }

    pub(super) fn deleted(self, piece: &CommentId) {
        _ = self
            .pieces
            .try_update(|held| held.retain(|held| held.id != *piece));
    }

    /// Whether the list was read and shows nothing.
    pub(super) fn nothing(self) -> bool {
        self.loaded.get() && self.pieces.with(Vec::is_empty)
    }
}

/// How many pieces are asked for: when asked again, as many as are shown and never fewer than a page; else a page.
pub(super) fn asked_up_to(paged: Paged, shown: usize) -> usize {
    match paged {
        Paged::Again => shown.max(A_PAGE),
        Paged::Afresh | Paged::More => A_PAGE,
    }
}

/// The pieces given since the list was read, and not done, among some found elsewhere.
pub(super) fn given_since(elsewhere: &[Comment], listed_at: OffsetDateTime) -> Vec<CommentId> {
    elsewhere
        .iter()
        .filter(|piece| !piece.done && piece.submitted_at.is_some_and(|at| at > listed_at))
        .map(|piece| piece.id.clone())
        .collect()
}

/// A piece marked done or not done leaves the pieces where it goes, else takes the place of the one held.
pub(super) fn marked_in(pieces: &mut Vec<Comment>, marked: Comment, goes: bool) {
    if goes {
        pieces.retain(|piece| piece.id != marked.id);
    } else if let Some(held) = pieces.iter_mut().find(|piece| piece.id == marked.id) {
        *held = marked;
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::comments::model::{About, ReadingCopyPlace, Visibility};
    use crate::readings::reading_copies::ReadingCopyId;

    fn a_piece(id: &str) -> Comment {
        Comment {
            id: CommentId::from(id.to_owned()),
            about: About::ReadingCopy {
                reading_copy: ReadingCopyId::from("reading-copy".to_owned()),
                place: ReadingCopyPlace::Whole,
            },
            visibility: Visibility::Members,
            text: Vec::new(),
            draft: false,
            by_you: false,
            written_by: None,
            by_a_guest: false,
            written_at: OffsetDateTime::UNIX_EPOCH,
            submitted_at: Some(OffsetDateTime::UNIX_EPOCH),
            edited: false,
            done: false,
            replies: 0,
            erased: false,
            replied_to_by_others: false,
            in_the_trash: false,
        }
    }

    fn named(pieces: &[Comment]) -> Vec<String> {
        pieces.iter().map(|piece| piece.id.to_string()).collect()
    }

    #[test]
    fn asked_again_asks_for_as_many_as_are_shown_and_at_least_a_page() {
        // expect: asked again, as many as are shown, never fewer than a page
        assert_eq!(asked_up_to(Paged::Again, A_PAGE + 7), A_PAGE + 7);
        assert_eq!(asked_up_to(Paged::Again, 3), A_PAGE);

        // and: afresh or for more, one page
        assert_eq!(asked_up_to(Paged::Afresh, A_PAGE + 7), A_PAGE);
        assert_eq!(asked_up_to(Paged::More, A_PAGE + 7), A_PAGE);
    }

    #[test]
    fn only_pieces_given_since_the_list_was_read_and_not_done_are_counted() {
        // given: the list read at a moment, and pieces given before, after, done after and not given at all
        let listed_at = OffsetDateTime::UNIX_EPOCH + Duration::hours(1);
        let after = Some(listed_at + Duration::minutes(1));
        let elsewhere = [
            a_piece("before"),
            Comment {
                submitted_at: after,
                ..a_piece("after")
            },
            Comment {
                submitted_at: after,
                done: true,
                ..a_piece("done")
            },
            Comment {
                submitted_at: None,
                ..a_piece("draft")
            },
        ];

        // when: what was given since is told
        let given = given_since(&elsewhere, listed_at);

        // then: only the piece given after and not done counts
        assert_eq!(given, [CommentId::from("after".to_owned())]);
    }

    #[test]
    fn a_piece_marked_leaves_where_it_goes_and_else_takes_its_new_form() {
        // given: two pieces listed
        let mut pieces = vec![a_piece("first"), a_piece("second")];

        // when: the first is marked done where it stays shown
        marked_in(
            &mut pieces,
            Comment {
                done: true,
                ..a_piece("first")
            },
            false,
        );

        // then: it takes its new form where it stood
        assert_eq!(named(&pieces), ["first", "second"]);
        assert!(pieces[0].done);

        // when: the second is marked done where it goes
        marked_in(
            &mut pieces,
            Comment {
                done: true,
                ..a_piece("second")
            },
            true,
        );

        // then: it leaves the list
        assert_eq!(named(&pieces), ["first"]);
    }
}
