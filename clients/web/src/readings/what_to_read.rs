use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback;
use crate::feedback::model::FeedbackCount;
use crate::readings::reading_copies::{Extent, ListedReadingCopy, ReadingCopyId};
use crate::readings::switcher::{PANEL, Switcher};
use crate::shared::browser::route;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

fn extent(extent: Extent) -> String {
    match extent {
        Extent::Book => speech::say("copy-extent-book"),
        Extent::Sections(count) => {
            speech::say_with("copy-extent-sections", &[("count", count.into())])
        }
        Extent::Scenes(count) => speech::say_with("copy-extent-scenes", &[("count", count.into())]),
    }
}

/// The panel the switcher opens: the live work and every copy to read, each copy with how much of its feedback is
/// not done and whether you watch it, and, for whoever may, a way to share a new copy.
#[derive(Clone, Copy)]
pub(crate) struct WhatToRead {
    switcher: Switcher,
    counts: LocalResource<HashMap<ReadingCopyId, FeedbackCount>>,
    watched: LocalResource<HashSet<ReadingCopyId>>,
}

impl WhatToRead {
    pub(crate) fn in_switcher(switcher: Switcher) -> Self {
        let copies = switcher.bar.copies;
        let listed = move || -> Vec<ReadingCopyId> {
            copies
                .get()
                .map(|listed| listed.iter().map(|copy| copy.id.clone()).collect())
                .unwrap_or_default()
        };

        Self {
            switcher,
            counts: LocalResource::new(move || {
                let listed = listed();

                async move {
                    feedback::service::counted_on_reading_copies(&listed)
                        .await
                        .unwrap_or_default()
                }
            }),
            watched: LocalResource::new(move || {
                let listed = listed();

                async move {
                    feedback::service::watched_among(&listed)
                        .await
                        .unwrap_or_default()
                }
            }),
        }
    }

    pub(crate) fn view(self) -> impl IntoView {
        let bar = self.switcher.bar;

        html::div()
            .id(PANEL)
            .class("what-to-read")
            .role("dialog")
            .attr("aria-label", speech::said("reading-what-to-read"))
            .on(ev::keydown, move |pressed| {
                if pressed.key() == "Escape" {
                    self.switcher.close();
                }
            })
            .child((
                bar.slug
                    .with_value(|slug| live_entry(slug, bar.reading_live())),
                move || self.entries(),
                move || {
                    self.switcher.may_share.get().then(|| {
                        html::button()
                            .r#type("button")
                            .class("share")
                            .on(ev::click, move |_| self.switcher.share())
                            .child(speech::said("share-copy"))
                    })
                },
            ))
    }

    /// Every copy to read, once they are known.
    fn entries(self) -> Option<impl IntoView + use<>> {
        let bar = self.switcher.bar;
        let reading_copy = bar
            .reading_copy
            .map(|reading_copy| reading_copy.get_value());

        bar.copies.get().map(|listed| {
            CopyEntries {
                slug: bar.slug.get_value(),
                reading_copy,
                listed: listed.to_vec(),
                counts: self.counts.get().unwrap_or_default(),
                watched: self.watched.get().unwrap_or_default(),
            }
            .view()
        })
    }
}

fn live_entry(slug: &str, here: bool) -> impl IntoView + use<> {
    html::a()
        .href(route::reading(slug))
        .class(if here { "entry here" } else { "entry" })
        .attr("aria-current", here.then_some("true"))
        .child((
            html::span()
                .class("name")
                .child(speech::said("reading-live")),
            html::span()
                .class("chips")
                .child(crate::readings::switcher::live_mark()),
        ))
}

/// Every copy to read in the panel, under how many there are: each with whether it is the one read,
/// how much of its feedback is not done, and whether you watch it.
struct CopyEntries {
    slug: String,
    /// The reading copy read; none on the live work.
    reading_copy: Option<ReadingCopyId>,
    listed: Vec<ListedReadingCopy>,
    counts: HashMap<ReadingCopyId, FeedbackCount>,
    watched: HashSet<ReadingCopyId>,
}

impl CopyEntries {
    fn view(self) -> impl IntoView + use<> {
        let count = u32::try_from(self.listed.len()).unwrap_or(u32::MAX);
        let entries = self
            .listed
            .iter()
            .map(|copy| self.entry(copy))
            .collect::<Vec<_>>();

        (
            html::h2().child(speech::say_with(
                "reading-copies",
                &[("count", count.into())],
            )),
            (count == 0).then(|| {
                html::p()
                    .class("none")
                    .child(speech::said("reading-no-copies"))
            }),
            entries,
        )
    }

    fn entry(&self, copy: &ListedReadingCopy) -> impl IntoView + use<> {
        let here = self.reading_copy.as_ref() == Some(&copy.id);
        let counted = self.counts.get(&copy.id).copied().unwrap_or_default();
        let watching = self.watched.contains(&copy.id).then(watched_mark);

        html::a()
            .href(route::reading_copy(&self.slug, &copy.id.to_string()))
            .class(if here { "entry here" } else { "entry" })
            .attr("aria-current", here.then_some("true"))
            .child((
                html::span().class("name").child(copy.name.clone()),
                html::span().class("meta").child(format!(
                    "{} · {}",
                    maker(copy),
                    extent(copy.extent)
                )),
                html::span().class("chips").child((
                    watching,
                    how_far_chip(&copy.id),
                    feedback_chips(counted),
                    chips(copy),
                )),
            ))
    }
}

fn maker(copy: &ListedReadingCopy) -> String {
    if copy.made_by_you {
        speech::say("copy-by-you")
    } else {
        copy.maker
            .clone()
            .unwrap_or_else(|| speech::say("copy-by-a-former-member"))
    }
}

/// The eye on a copy you watch, so you are told of feedback given on it.
fn watched_mark() -> impl IntoView {
    html::span()
        .class("chip watched")
        .attr("title", speech::said("copy-watched"))
        .child((
            icons::mark(Icon::Watch),
            html::span()
                .class("visually-hidden")
                .child(speech::said("copy-watched")),
        ))
}

/// How far you read a copy on this device, where you opened it here.
fn how_far_chip(copy: &ReadingCopyId) -> impl IntoView + use<> {
    crate::readings::left_off::how_far(crate::readings::left_off::recalled(copy).as_ref())
        .map(|how_far| html::span().class("chip how-far").child(how_far))
}

/// How much of a copy's feedback is not done yet, and how many drafts of yours wait on it, where there is any.
fn feedback_chips(held: FeedbackCount) -> impl IntoView {
    (
        (held.not_done > 0).then(|| {
            html::span().class("chip not-done").child(speech::say_with(
                "copy-not-done",
                &[("count", held.not_done.into())],
            ))
        }),
        (held.your_drafts > 0).then(|| {
            html::span().class("chip drafts").child(speech::say_with(
                "copy-your-drafts",
                &[("count", held.your_drafts.into())],
            ))
        }),
    )
}

fn chips(copy: &ListedReadingCopy) -> Vec<impl IntoView + use<>> {
    let open = match (copy.open, copy.open_until) {
        (true, Some(until)) => (
            "chip open",
            speech::say_with(
                "copy-open-until",
                &[("day", crate::readings::switcher::day(until).into())],
            ),
        ),
        (true, None) => ("chip open", speech::say("copy-open-no-end")),
        (false, until) => (
            "chip closed",
            speech::say_with(
                "copy-closed-since",
                &[(
                    "day",
                    until
                        .map(crate::readings::switcher::day)
                        .unwrap_or_default()
                        .into(),
                )],
            ),
        ),
    };
    let kept = match copy.deleted_on {
        Some(on) => speech::say_with(
            "copy-deleted-on",
            &[("day", crate::readings::switcher::day(on).into())],
        ),
        None => speech::say("copy-kept"),
    };

    vec![
        html::span().class(open.0).child(open.1),
        html::span().class("chip").child(kept),
    ]
}
