use feedback_contract::SubjectDTO;
use leptos::prelude::*;
use leptos_router::hooks;

use crate::feedback::column::listed;
use crate::feedback::column::{FEEDBACK, FeedbackColumn};
use crate::feedback::followed;
use crate::feedback::followed::FollowedFeedback;
use crate::feedback::model::{About, Feedback, FeedbackId, FeedbackKind, ReadingCopyPlace};
use crate::feedback::service;
use crate::feedback::service::Asked;
use crate::feedback::thread;
use crate::readings;
use crate::readings::model::Work;

impl FeedbackColumn {
    /// Takes in what is heard about the copy's feedback: what went is dropped, what changed is asked for,
    /// and all of it is asked anew at first and whenever something was missed.
    pub(super) fn follow_what_is_heard(self) {
        let subject =
            SubjectDTO::ReadingCopy(self.reading_copy.get_value().to_string()).to_string();
        let followed = expect_context::<FollowedFeedback>();
        Effect::new(move |heard_before: Option<()>| {
            let heard = followed.heard();
            if heard_before.is_none() || heard.missed {
                self.ask_anew();
                return;
            }
            let any_gone = self
                .feedback
                .with_untracked(|feedback| feedback.iter().any(|piece| heard.is_gone(&piece.id)));
            if any_gone {
                self.feedback
                    .update(|feedback| feedback.retain(|piece| !heard.is_gone(&piece.id)));
            }
            let changed = heard.changed_on(&subject);
            if changed.is_empty() {
                return;
            }
            leptos::task::spawn_local(async move {
                if let Ok(found) = service::pieces(&changed).await {
                    _ = self.feedback.try_update(|feedback| {
                        followed::taken_in(feedback, &changed, found, true);
                    });
                }
            });
        });
    }

    /// Asks for the copy's feedback anew: everyone's submitted, then your drafts.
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
                Ok(found) => _ = self.feedback.try_set(found),
                Err(failure) => self.failed.tell(failure),
            }
        });
    }

    /// Where the copy was opened at a piece of its feedback (`?feedback=`), as from the writing view or a mail,
    /// brings that piece's place into sight once the feedback and the text are there, and makes it pulse;
    /// a reply opens the column at its thread, pointed out there, its piece's place only brought into sight,
    /// so pointing at it does not end the reply's pulse.
    pub(super) fn point_at_the_piece_opened_at(self) {
        let Some(asked) =
            untrack(|| hooks::use_query_map().read().get("feedback")).map(FeedbackId::from)
        else {
            return;
        };
        let threads = expect_context::<thread::Threads>();
        let root = RwSignal::new(None::<(FeedbackId, bool)>);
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
            let place = self.feedback.with(|feedback| {
                feedback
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
                crate::feedback::column::following::pointed_at_once_drawn(piece, DRAWN_WITHIN);
            }
        });
    }

    /// A piece asked for that the picker narrowed away is shown anyway: the column shows every comment again.
    fn show_whoever_sees(self, piece: &FeedbackId) {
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

    /// Paints the passages of the drafts, the members' comments not done and done,
    /// and the comments for the readers in the text, each in the colour of who sees it.
    pub(super) fn mark_in_the_text(self) {
        let given = self.shown;
        let members = Memo::new(move |_| {
            given.with(|given| listed::given_among(given, FeedbackKind::Comment))
        });
        let readers = Memo::new(move |_| {
            given.with(|given| listed::given_among(given, FeedbackKind::Remark))
        });
        let not_done =
            Memo::new(move |_| members.with(|members| listed::done_among(members, false, false)));
        let done =
            Memo::new(move |_| members.with(|members| listed::done_among(members, true, false)));
        crate::feedback::column::following::marked_in_the_text(
            DRAFTS_IN_THE_TEXT,
            self.drafts,
            self.work,
        );
        crate::feedback::column::following::marked_in_the_text(
            GIVEN_IN_THE_TEXT,
            not_done,
            self.work,
        );
        crate::feedback::column::following::marked_in_the_text(DONE_IN_THE_TEXT, done, self.work);
        crate::feedback::column::following::marked_in_the_text(
            READERS_IN_THE_TEXT,
            readers,
            self.work,
        );
    }
}

/// How many frames a piece asked to be shown may take to be drawn in the column, about a second.
const DRAWN_WITHIN: u32 = 60;

pub(super) fn pointed_at_once_drawn(piece: FeedbackId, frames_left: u32) {
    _ = request_animation_frame(move || {
        let drawn = document()
            .query_selector(&format!("#{FEEDBACK} [data-feedback=\"{piece}\"]"))
            .ok()
            .flatten();
        match drawn {
            Some(found) => readings::pointing::pulse(found),
            None => {
                if frames_left > 0 {
                    crate::feedback::column::following::pointed_at_once_drawn(
                        piece,
                        frames_left - 1,
                    );
                }
            }
        }
    });
}

/// The names the passages of feedback are painted under in the text, as `::highlight(name)` styles them:
/// your drafts, the members' comments not done yet and those done, and the comments for the readers.
const DRAFTS_IN_THE_TEXT: &str = "feedback-draft";
const GIVEN_IN_THE_TEXT: &str = "feedback-given";
const DONE_IN_THE_TEXT: &str = "feedback-done";
const READERS_IN_THE_TEXT: &str = "feedback-remark";

/// Marks the passages of some feedback in the copy's text under a name, whenever that feedback or the text change,
/// and no more once the copy is left.
/// They are painted, not wrapped, so nothing of the text as it is drawn is touched.
pub(super) fn marked_in_the_text(
    name: &'static str,
    pieces: Memo<Vec<Feedback>>,
    work: RwSignal<Option<Work>>,
) {
    Effect::new(move |_| {
        let places: Vec<ReadingCopyPlace> = pieces.with(|pieces| {
            pieces
                .iter()
                .map(|draft| {
                    let About::ReadingCopy { place, .. } = &draft.about;
                    place.clone()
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
