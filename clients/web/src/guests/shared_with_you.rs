use std::collections::HashMap;

use leptos::prelude::*;
use leptos::{IntoView, ev, html, task, view};
use leptos_router::components::A;
use time::OffsetDateTime;

use crate::feedback::service as feedback;
use crate::guests::model::JoinedSubject;
use crate::guests::service;
use crate::readings::left_off::Progress;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::browser::moment;
use crate::shared::browser::route;
use crate::shared::components::blocks;
use crate::shared::components::blocks::PageFrame;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem;
use crate::shell;
use crate::speech;

/// What an account joined through links, once asked; nothing is asked without accounts, as nobody joins there.
pub fn joined_subjects(
    with_accounts: bool,
) -> RwSignal<Option<Result<Vec<JoinedSubject>, ApiError>>> {
    let joined = RwSignal::new(None);
    if with_accounts {
        task::spawn_local(async move {
            _ = joined.try_set(Some(service::joined().await));
        });
    }

    joined
}

/// How many subjects an account joined, as far as it is known; none while it is asked or where asking failed.
pub fn how_many_joined(
    joined: RwSignal<Option<Result<Vec<JoinedSubject>, ApiError>>>,
) -> Signal<usize> {
    Signal::derive(move || {
        joined.with(|joined| match joined {
            Some(Ok(joined)) => joined.len(),
            Some(Err(_)) | None => 0,
        })
    })
}

/// The pills leading between the account's own projects and what others shared with it, the list shown marked,
/// what is shared counted.
pub fn listing_tabs(joined: Signal<usize>) -> impl IntoView {
    blocks::tabs(
        "shared-listings",
        view! {
            <A href=route::WORKSPACE exact=true>
                {speech::said("workspace-heading")}
            </A>
            <A href=route::SHARED_WITH_YOU exact=true>
                {speech::said("shared-with-you")}
                " · "
                {move || joined.get().to_string()}
            </A>
        },
    )
}

/// What others shared with an account through links it joined, each a reading copy of their work,
/// the newest joined first; one closed for feedback stays, greyed, to be read.
#[component]
pub fn SharedWithYouPage(with_accounts: bool) -> impl IntoView {
    let joined = joined_subjects(with_accounts);
    let drafts = drafts_waiting_in(joined);

    let counted = how_many_joined(joined);

    (
        shell::masthead(None),
        blocks::page(PageFrame {
            style_class: "shared-with-you",
            heading: speech::said("shared-with-you"),
            lead: Some("shared-with-you-tagline"),
            tabs: crate::guests::shared_with_you::listing_tabs(counted),
            content: blocks::card("listed", move || match joined.get() {
                None => html::p()
                    .class("empty")
                    .child(speech::said("loading"))
                    .into_any(),
                Some(Err(failure)) => problem::problem(failure).into_any(),
                Some(Ok(joined)) => {
                    if joined.is_empty() {
                        return html::p()
                            .class("empty")
                            .child(speech::said("shared-with-you-empty"))
                            .into_any();
                    }

                    html::ul()
                        .class("shared")
                        .child(
                            joined
                                .into_iter()
                                .map(|joined| SharedRow::of(joined, drafts).view())
                                .collect_view(),
                        )
                        .into_any()
                }
            }),
        }),
    )
}

/// A reading copy shared with the account: marked as one, of whose work, who shared it,
/// until when it is open for feedback or since when it is closed, how many drafts wait there unsent,
/// and how far it was read on this device, with a way to mark it read, or not read again.
#[derive(Clone, Copy)]
struct SharedRow {
    joined: StoredValue<JoinedSubject>,
    progress: Progress,
    /// Whether it is closed for feedback.
    closed: bool,
    /// How many drafts of the account wait there unsent, as the feedback counts them.
    waiting: Signal<u32>,
}

impl SharedRow {
    fn of(joined: JoinedSubject, drafts: RwSignal<HashMap<ReadingCopyId, u32>>) -> Self {
        let reading_copy = ReadingCopyId::from(joined.subject.id().to_owned());
        let progress = Progress::of(reading_copy.clone());
        let closed = crate::guests::shared_with_you::is_closed(&joined, moment::now());

        Self {
            joined: StoredValue::new(joined),
            progress,
            closed,
            waiting: Signal::derive(move || {
                drafts.with(|drafts| drafts.get(&reading_copy).copied().unwrap_or(0))
            }),
        }
    }

    fn view(self) -> impl IntoView {
        html::li().class(("closed", self.closed)).child((
            html::span()
                .class("book")
                .attr("aria-hidden", "true")
                .child(icons::mark(Icon::Book)),
            self.what(),
            self.aside(),
        ))
    }

    /// What it is, of whose work and who shared it, how long it is open, and how far it was read.
    fn what(self) -> impl IntoView {
        self.joined.with_value(|joined| {
            let kind = match &joined.shared_by {
                Some(name) => {
                    speech::say_with("shared-reading-copy-by", &[("by", name.clone().into())])
                }
                None => speech::say("shared-reading-copy"),
            };
            let named = match &joined.work_name {
                Some(work) => format!("{work} · {}", joined.subject_name),
                None => joined.subject_name.clone(),
            };
            let href = route::shared_subject(joined.subject.kind(), joined.subject.id());
            let progress = self.progress;
            let waiting = self.waiting;

            html::div().class("what").child((
                html::span().class("kind").child(kind),
                view! {
                    <A href=href attr:class="name">
                        {named}
                    </A>
                },
                html::div().class("chips").child((
                    open_for_feedback(joined.open_until, self.closed),
                    move || crate::guests::shared_with_you::drafts_waiting(waiting.get()),
                    move || {
                        crate::readings::left_off::how_far(progress.left_off().as_ref())
                            .map(|how_far| html::span().class("chip how-far").child(how_far))
                    },
                )),
            ))
        })
    }

    /// When it was joined, and marking it read, or not read again.
    fn aside(self) -> impl IntoView {
        let joined_at = self.joined.with_value(|joined| joined.joined_at);
        let progress = self.progress;

        html::div().class("aside").child((
            html::span().class("stamp").child(speech::say_with(
                "shared-joined",
                &[("day", moment::human_day(joined_at).into())],
            )),
            html::button()
                .r#type("button")
                .class("turning")
                .on(ev::click, move |_| progress.turn_read())
                .child(move || {
                    speech::say(if progress.read_to_the_end() {
                        "copy-mark-not-read"
                    } else {
                        "copy-mark-read"
                    })
                }),
        ))
    }
}

/// How many drafts of the account wait unsent in each copy joined that is still open,
/// asked once for all of them as soon as the copies are known.
fn drafts_waiting_in(
    joined: RwSignal<Option<Result<Vec<JoinedSubject>, ApiError>>>,
) -> RwSignal<HashMap<ReadingCopyId, u32>> {
    let waiting = RwSignal::new(HashMap::new());
    Effect::new(move |asked: Option<bool>| {
        if asked == Some(true) {
            return true;
        }
        let Some(copies) = joined.with(|joined| match joined {
            Some(Ok(joined)) => Some(crate::guests::shared_with_you::copies_to_count(
                joined,
                moment::now(),
            )),
            Some(Err(_)) | None => None,
        }) else {
            return false;
        };
        task::spawn_local(async move {
            if let Ok(counted) = feedback::counted_on_reading_copies(&copies).await {
                _ = waiting.try_set(
                    counted
                        .into_iter()
                        .map(|(copy, count)| (copy, count.your_drafts))
                        .collect(),
                );
            }
        });

        true
    });

    waiting
}

/// The copies joined that are still open at a moment, as only those take drafts.
fn copies_to_count(joined: &[JoinedSubject], now: OffsetDateTime) -> Vec<ReadingCopyId> {
    joined
        .iter()
        .filter(|joined| !crate::guests::shared_with_you::is_closed(joined, now))
        .map(|joined| ReadingCopyId::from(joined.subject.id().to_owned()))
        .collect()
}

/// Whether a copy joined is closed for feedback at a moment.
fn is_closed(joined: &JoinedSubject, now: OffsetDateTime) -> bool {
    joined.open_until.is_some_and(|until| until <= now)
}

/// How many drafts wait unsent in the copy, shown only while there are some.
fn drafts_waiting(drafts: u32) -> Option<impl IntoView + use<>> {
    (drafts > 0).then(|| {
        html::span().class("chip drafts").child(speech::say_with(
            "shared-drafts-waiting",
            &[("drafts", drafts.into())],
        ))
    })
}

/// Until when the copy is open for feedback, or since when it is closed.
fn open_for_feedback(open_until: Option<OffsetDateTime>, closed: bool) -> impl IntoView {
    let (class, text) = match open_until {
        Some(until) => {
            let day = moment::human_day(until);
            match closed {
                true => (
                    "chip closed",
                    speech::say_with("shared-closed-on", &[("day", day.into())]),
                ),
                false => (
                    "chip open",
                    speech::say_with("guest-open-until", &[("day", day.into())]),
                ),
            }
        }
        None => ("chip open", speech::say("guest-open")),
    };

    html::span().class(class).child(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guests::model::Subject;

    fn joined(copy: &str, open_until: Option<i64>) -> JoinedSubject {
        JoinedSubject {
            subject: Subject::ReadingCopy(ReadingCopyId::from(copy.to_owned())),
            subject_name: copy.to_owned(),
            work_name: None,
            shared_by: None,
            open_until: open_until.map(at),
            joined_at: at(0),
        }
    }

    fn at(seconds: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(seconds).expect("a moment")
    }

    #[test]
    fn the_drafts_are_counted_in_every_copy_still_open_and_in_none_closed() {
        // given: copies joined, open for good, open a while longer and closed
        let joined = vec![
            joined("copy_open", None),
            joined("copy_open_a_while", Some(2_000)),
            joined("copy_closed", Some(500)),
        ];

        // when: the copies to count drafts in are chosen at a moment between
        let counted = crate::guests::shared_with_you::copies_to_count(&joined, at(1_000));

        // then: they are those still open, all asked for at once
        assert_eq!(
            counted,
            vec![
                ReadingCopyId::from("copy_open".to_owned()),
                ReadingCopyId::from("copy_open_a_while".to_owned()),
            ],
            "a closed copy takes no drafts, and the feedback refuses to count on it for a guest"
        );
    }
}
