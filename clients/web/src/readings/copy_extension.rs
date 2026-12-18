use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use time::{Date, Duration, OffsetDateTime, UtcOffset};

use crate::act::{Act, Here};
use crate::dialog;
use crate::moment;
use crate::problem::Refused;
use crate::readings::copy_tools::{Asking, Changing};
use crate::readings::service;
use crate::readings::sharing;
use crate::readings::sharing::{Extending, TimesToExtend};
use crate::speech;

/// The dialog a copy's times are moved later in: until when it is open, and when it is deleted.
#[derive(Clone, Copy)]
pub(crate) struct CopyExtension {
    asking: RwSignal<Option<Asking>>,
    now: OffsetDateTime,
    here: UtcOffset,
    /// Until when the copy is open and when it is deleted, as they stand.
    stands: (Option<OffsetDateTime>, Option<OffsetDateTime>),
    open: RwSignal<Extending>,
    kept: RwSignal<Extending>,
    /// Until when the copy is open and when it is deleted, once moved as chosen.
    moved: Memo<(Option<OffsetDateTime>, Option<OffsetDateTime>)>,
    failed: Refused,
    extending: Act,
}

impl CopyExtension {
    pub(crate) fn of(changing: Changing, asking: RwSignal<Option<Asking>>) -> Self {
        let now = OffsetDateTime::now_utc();
        let here = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
        let stands = changing
            .chosen
            .with_untracked(|held| held.as_ref().map(|copy| (copy.open_until, copy.deleted_on)))
            .unwrap_or((None, None));
        let open = RwSignal::new(Extending::AsItIs);
        let kept = RwSignal::new(Extending::AsItIs);
        let moved = Memo::new(move |_| {
            sharing::extended(TimesToExtend {
                now,
                here,
                stands,
                open: open.get(),
                kept: kept.get(),
            })
        });
        let failed = Refused::new();

        Self {
            asking,
            now,
            here,
            stands,
            open,
            kept,
            moved,
            failed,
            extending: Act::new(move |(), here_still: Here| {
                let reading_copy = changing.reading_copy();
                let (open_until, deleted_on) = moved.get_untracked();

                async move {
                    let Some(reading_copy) = reading_copy else {
                        return;
                    };
                    match service::extend_copy(&reading_copy, open_until, deleted_on).await {
                        Ok(extended) => {
                            if here_still.still() {
                                changing.changed(extended);
                                asking.set(None);
                            }
                        }
                        Err(failure) => failed.tell(failure),
                    }
                }
            }),
        }
    }

    /// A day some days after a time as it stands, or after today where it has passed, where the reader is.
    fn later_day(self, stands: Option<OffsetDateTime>, days: i64) -> Date {
        stands
            .map_or(self.now, |stands| stands.max(self.now))
            .to_offset(self.here)
            .date()
            + Duration::days(days)
    }

    pub(crate) fn view(self) -> impl IntoView {
        let close = move || self.asking.set(None);

        dialog::modal(
            Signal::derive(speech::said("copy-extend-title")),
            "copy-extend share-copy",
            close,
            (
                self.open_field(),
                self.kept_field(),
                self.failed.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("share-cancel")),
                    html::button()
                        .r#type("button")
                        .class("primary")
                        .disabled(move || self.moved.get() == self.stands)
                        .attr("aria-busy", move || self.extending.busy())
                        .on(ev::click, move |_| self.extending.start(()))
                        .child(speech::said("copy-extend-confirm")),
                )),
            ),
        )
    }

    /// Until when the copy is open; where it is open to no end, nothing to choose.
    fn open_field(self) -> impl IntoView {
        let open = self.open;

        html::div().class("field").child((
            html::span()
                .class("label")
                .child(speech::said("share-open")),
            self.stands.0.map(|_| {
                crate::readings::how_long_shared::chosen_among(
                    "share-open",
                    open,
                    vec![
                        ("extend-as-is", Extending::AsItIs),
                        ("extend-7", Extending::Days(7)),
                        ("extend-30", Extending::Days(30)),
                        ("share-open-no-end", Extending::NoEnd),
                        (
                            "share-open-until",
                            Extending::Until(self.later_day(self.stands.0, 30)),
                        ),
                    ],
                    same_choice,
                )
            }),
            crate::readings::copy_extension::day_chosen("share-open-on", open),
            html::p()
                .class("hint")
                .child(move || match self.moved.get().0 {
                    Some(until) => crate::readings::share_dialog::said_with(
                        "share-open-hint",
                        &[("day", moment::human_day(until))],
                    ),
                    None => speech::say("share-open-hint-no-end"),
                }),
        ))
    }

    /// When the copy is deleted; where it is kept for ever, nothing to choose.
    fn kept_field(self) -> impl IntoView {
        let kept = self.kept;

        html::div().class("field").child((
            html::span()
                .class("label")
                .child(speech::said("share-kept")),
            self.stands.1.map(|_| {
                crate::readings::how_long_shared::chosen_among(
                    "share-kept",
                    kept,
                    vec![
                        ("extend-as-is", Extending::AsItIs),
                        ("extend-90", Extending::Days(90)),
                        ("extend-365", Extending::Days(365)),
                        ("share-kept-ever", Extending::NoEnd),
                        (
                            "share-kept-until",
                            Extending::Until(self.later_day(self.stands.1, 90)),
                        ),
                    ],
                    same_choice,
                )
            }),
            crate::readings::copy_extension::day_chosen("share-kept-on", kept),
            html::p()
                .class("hint")
                .child(move || match self.moved.get().1 {
                    Some(on) => crate::readings::share_dialog::said_with(
                        "share-kept-hint",
                        &[("day", moment::human_day(on))],
                    ),
                    None => speech::say("share-kept-hint-ever"),
                }),
        ))
    }
}

/// The field a day of one's own is chosen in, shown while such a day is chosen.
fn day_chosen(label: &'static str, extending: RwSignal<Extending>) -> impl IntoView {
    crate::readings::how_long_shared::date_field(
        label,
        move || match extending.get() {
            Extending::Until(day) => Some(day),
            _ => None,
        },
        move |day| extending.set(Extending::Until(day)),
    )
}

/// Whether a choice is the one shown pressed.
/// A day of one's own counts as one choice, whichever day it is.
fn same_choice(chosen: Extending, option: Extending) -> bool {
    match (chosen, option) {
        (Extending::Until(_), Extending::Until(_)) => true,
        (chosen, option) => chosen == option,
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn a_day_of_one_own_is_one_choice_whichever_day_it_is() {
        // given: a day chosen, and the choice of a day offered with another
        let chosen = Extending::Until(date!(2027 - 03 - 01));
        let offered = Extending::Until(date!(2027 - 04 - 01));

        // when: it is asked whether the offer is the one chosen
        let same = same_choice(chosen, offered);

        // then: it is
        assert!(same);
        // and: other choices are the same only when they are equal
        assert!(same_choice(Extending::Days(7), Extending::Days(7)));
        assert!(!same_choice(Extending::Days(7), Extending::Days(30)));
        assert!(!same_choice(Extending::AsItIs, offered));
    }
}
