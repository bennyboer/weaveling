use comments_contract::SubjectDTO;
use leptos::prelude::*;
use leptos_router::hooks;

use crate::comments::column::listed;
use crate::comments::column::{COMMENTS, CommentsColumn};
use crate::comments::followed;
use crate::comments::followed::FollowedComments;
use crate::comments::model::{About, Comment, CommentId, ReadingCopyPlace, Visibility};
use crate::comments::service;
use crate::comments::service::Asked;
use crate::comments::thread;
use crate::readings;
use crate::readings::model::Work;

impl CommentsColumn {
    /// Takes in what is heard about the copy's comments: what went is dropped, what changed is asked for,
    /// and all of it is asked anew at first and whenever something was missed.
    pub(super) fn follow_what_is_heard(self) {
        let subject =
            SubjectDTO::ReadingCopy(self.reading_copy.get_value().to_string()).to_string();
        let followed = expect_context::<FollowedComments>();
        Effect::new(move |heard_before: Option<()>| {
            let heard = followed.heard();
            if heard_before.is_none() || heard.missed {
                self.ask_anew();
                return;
            }
            let any_gone = self
                .comments
                .with_untracked(|comments| comments.iter().any(|piece| heard.is_gone(&piece.id)));
            if any_gone {
                self.comments
                    .update(|comments| comments.retain(|piece| !heard.is_gone(&piece.id)));
            }
            let changed = heard.changed_on(&subject);
            if changed.is_empty() {
                return;
            }
            leptos::task::spawn_local(async move {
                if let Ok(found) = service::pieces(&changed).await {
                    _ = self.comments.try_update(|comments| {
                        followed::taken_in(comments, &changed, found, true);
                    });
                }
            });
        });
    }

    /// Asks for the copy's comments anew: everyone's submitted, then your drafts.
    fn ask_anew(self) {
        let asked = Asked::in_reading_copy(&self.reading_copy.get_value());
        leptos::task::spawn_local(async move {
            let found = match service::submitted(&asked, None).await {
                Ok(mut found) => service::drafts(&asked).await.map(|drafts| {
                    found.extend(drafts);
                    found
                }),
                Err(failure) => Err(failure),
            };
            match found {
                Ok(found) => _ = self.comments.try_set(found),
                Err(failure) => self.failed.tell(failure),
            }
        });
    }

    /// Where the copy was opened at one of its comments (`?comment=`), as from the writing view or a mail,
    /// brings that piece's place into sight once the comments and the text are there, and makes it pulse;
    /// a reply opens the column at its thread, pointed out there, its piece's place only brought into sight,
    /// so pointing at it does not end the reply's pulse.
    pub(super) fn point_at_the_piece_opened_at(self) {
        let Some(asked) =
            untrack(|| hooks::use_query_map().read().get("comment")).map(CommentId::from)
        else {
            return;
        };
        let threads = expect_context::<thread::Threads>();
        let root = RwSignal::new(None::<(CommentId, bool)>);
        leptos::task::spawn_local(async move {
            if let Ok(Some((piece, reply))) = service::on_its_page(&asked).await {
                let to_a_reply = reply.is_some();
                if let Some(reply) = reply {
                    threads.opened_at(piece.id.clone(), piece.replies, reply);
                    self.drawer.open();
                }
                _ = root.try_set(Some((piece.id, to_a_reply)));
            }
        });
        Effect::new(move |pointed: Option<bool>| {
            if pointed == Some(true) {
                return true;
            }
            let Some((asked, to_a_reply)) = root.get() else {
                return false;
            };
            let place = self.comments.with(|comments| {
                comments
                    .iter()
                    .find(|piece| piece.id == asked)
                    .map(|piece| piece.about.clone())
            });
            let Some(About::ReadingCopy { place, .. }) = place else {
                return false;
            };
            if self.work.with(Option::is_none) {
                return false;
            }
            _ = request_animation_frame(move || {
                _ = request_animation_frame(move || {
                    if to_a_reply {
                        readings::pointing::bring_into_sight(&place);
                    } else {
                        readings::pointing::point_at(&place);
                    }
                });
            });

            true
        });
    }

    /// Points out each piece asked to be shown in the column, once it is drawn there.
    pub(super) fn point_at_what_is_asked(self) {
        Effect::new(move |_| {
            if let Some(piece) = self.asked.get() {
                self.show_whoever_sees(&piece);
                crate::comments::column::following::pointed_at_once_drawn(piece, DRAWN_WITHIN);
            }
        });
    }

    /// A piece asked for that the picker narrowed away is shown anyway: the column shows every comment again.
    fn show_whoever_sees(self, piece: &CommentId) {
        let narrowed_away = self
            .shown
            .with_untracked(|shown| shown.iter().all(|shown| &shown.id != piece))
            && self
                .given
                .with_untracked(|given| given.iter().any(|given| &given.id == piece));
        if narrowed_away {
            self.seen_by.set(None);
        }
    }

    /// Paints the passages of the drafts, the members' comments not done, your own alone not done,
    /// both of them done, and the comments for the readers in the text, each in the colour of who sees it.
    pub(super) fn mark_in_the_text(self) {
        let given = self.shown;
        let members =
            Memo::new(move |_| given.with(|given| listed::given_among(given, Visibility::Members)));
        let readers =
            Memo::new(move |_| given.with(|given| listed::given_among(given, Visibility::Readers)));
        let only_me =
            Memo::new(move |_| given.with(|given| listed::given_among(given, Visibility::Private)));
        let not_done =
            Memo::new(move |_| members.with(|members| listed::done_among(members, false, false)));
        let only_me_not_done =
            Memo::new(move |_| only_me.with(|only_me| listed::done_among(only_me, false, false)));
        let done = Memo::new(move |_| {
            let mut done = members.with(|members| listed::done_among(members, true, false));
            done.extend(only_me.with(|only_me| listed::done_among(only_me, true, false)));
            done
        });
        crate::comments::column::following::marked_in_the_text(
            DRAFTS_IN_THE_TEXT,
            self.drafts,
            self.work,
        );
        crate::comments::column::following::marked_in_the_text(
            GIVEN_IN_THE_TEXT,
            not_done,
            self.work,
        );
        crate::comments::column::following::marked_in_the_text(
            ONLY_ME_IN_THE_TEXT,
            only_me_not_done,
            self.work,
        );
        crate::comments::column::following::marked_in_the_text(DONE_IN_THE_TEXT, done, self.work);
        crate::comments::column::following::marked_in_the_text(
            READERS_IN_THE_TEXT,
            readers,
            self.work,
        );
    }
}

/// How many frames a piece asked to be shown may take to be drawn in the column, about a second.
const DRAWN_WITHIN: u32 = 60;

pub(super) fn pointed_at_once_drawn(piece: CommentId, frames_left: u32) {
    _ = request_animation_frame(move || {
        let drawn = document()
            .query_selector(&format!("#{COMMENTS} [data-comments=\"{piece}\"]"))
            .ok()
            .flatten();
        match drawn {
            Some(found) => readings::pointing::pulse(found),
            None => {
                if frames_left > 0 {
                    crate::comments::column::following::pointed_at_once_drawn(
                        piece,
                        frames_left - 1,
                    );
                }
            }
        }
    });
}

/// The names the passages of comments are painted under in the text, as `::highlight(name)` styles them:
/// your drafts, the members' comments not done yet, your own alone not done yet, those done,
/// and the comments for the readers.
const DRAFTS_IN_THE_TEXT: &str = "comments-draft";
const GIVEN_IN_THE_TEXT: &str = "comments-given";
const ONLY_ME_IN_THE_TEXT: &str = "comments-only-me";
const DONE_IN_THE_TEXT: &str = "comments-done";
const READERS_IN_THE_TEXT: &str = "comments-readers";

/// Marks the passages of some comments in the copy's text under a name, whenever those comments or the text change,
/// and no more once the copy is left.
/// They are painted, not wrapped, so nothing of the text as it is drawn is touched.
pub(super) fn marked_in_the_text(
    name: &'static str,
    pieces: Memo<Vec<Comment>>,
    work: RwSignal<Option<Work>>,
) {
    Effect::new(move |_| {
        let places: Vec<ReadingCopyPlace> = pieces.with(|pieces| {
            pieces
                .iter()
                .filter_map(|draft| {
                    draft
                        .about
                        .in_reading_copy()
                        .map(|(_, place)| place.clone())
                })
                .collect()
        });
        work.track();
        _ = request_animation_frame(move || {
            let words: Vec<_> = places
                .iter()
                .filter_map(readings::pointing::words_of)
                .collect();
            if words.is_empty() {
                readings::pointing::unhighlighted(name);
            } else {
                readings::pointing::highlighted(name, &words);
            }
        });
    });
    on_cleanup(move || readings::pointing::unhighlighted(name));
}
