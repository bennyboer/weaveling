use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::members::roles::Roles;
use crate::readings::reading_bar::ReadingBar;
use crate::readings::reading_copies::ListedReadingCopy;
use crate::readings::what_to_read::WhatToRead;
use crate::shared::browser::moment;
use crate::shared::components::disclosure::Disclosure;
use crate::speech;

/// The id of the panel the switcher opens.
pub(super) const PANEL: &str = "what-to-read";

pub(super) fn day(moment: time::OffsetDateTime) -> String {
    moment::human_day(moment)
}

/// The mark of the live work: a dot and the word, as it follows the authors' changes.
pub(super) fn live_mark() -> impl IntoView {
    html::span().class("chip live").child((
        html::span().class("dot").attr("aria-hidden", "true"),
        speech::said("reading-live-mark"),
    ))
}

/// The switcher: a button saying what is read and when, which opens a panel with the live work and every copy to read.
#[derive(Clone, Copy)]
pub(crate) struct Switcher {
    pub(super) bar: ReadingBar,
    disclosure: Disclosure,
    pub(super) may_share: Memo<bool>,
}

impl Switcher {
    pub(crate) fn in_bar(bar: ReadingBar) -> Self {
        let roles = expect_context::<Roles>();

        Self {
            bar,
            disclosure: Disclosure::new(),
            may_share: Memo::new(move |_| bar.slug.with_value(|slug| roles.may_write(slug))),
        }
    }

    /// What is read: the live work, or the copy's name.
    fn name(self) -> String {
        if self.bar.reading_live() {
            speech::say("reading-live")
        } else {
            self.bar
                .chosen
                .with(|held| held.as_ref().map(|copy| copy.name.clone()))
                .unwrap_or_default()
        }
    }

    /// When what is read stands: the live mark, or the copy's times with how far it is read.
    fn when(self) -> Option<AnyView> {
        if self.bar.reading_live() {
            return Some(live_mark().into_any());
        }
        self.bar.chosen.get().map(|copy| {
            let how_far = self.bar.progress.and_then(|progress| {
                crate::readings::left_off::how_far(progress.left_off().as_ref())
            });
            match how_far {
                Some(how_far) => format!(
                    "{} · {how_far}",
                    crate::readings::switcher::copy_line(&copy)
                ),
                None => crate::readings::switcher::copy_line(&copy),
            }
            .into_any()
        })
    }

    /// Closes the panel, and gives the focus back to the switcher.
    pub(super) fn close(self) {
        self.disclosure.close();
        self.disclosure.give_focus_back();
    }

    /// Closes the panel, and opens the dialog that makes a new copy.
    pub(super) fn share(self) {
        self.disclosure.close();
        self.bar.sharing.set(true);
    }

    pub(crate) fn view(self) -> impl IntoView {
        self.disclosure.holder().class("switching").child((
            self.disclosure
                .button()
                .class("switcher")
                .attr("aria-haspopup", "dialog")
                .attr("aria-controls", PANEL)
                .child((
                    html::small().child(speech::said("reading-reading")),
                    html::b().child(move || self.name()),
                    html::span().class("when").child(move || self.when()),
                )),
            self.disclosure
                .shown(move || untrack(|| WhatToRead::in_switcher(self)).view()),
        ))
    }
}

/// When a copy was frozen, until when it is open, and when it is deleted, in one quiet line.
pub(crate) fn copy_line(copy: &ListedReadingCopy) -> String {
    let frozen = speech::say_with("copy-line-frozen", &[("day", day(copy.made_at).into())]);
    let open = match (copy.open, copy.open_until) {
        (true, Some(until)) => {
            speech::say_with("copy-line-open-until", &[("day", day(until).into())])
        }
        (true, None) => speech::say("copy-line-open-no-end"),
        (false, until) => speech::say_with(
            "copy-line-closed",
            &[("day", until.map(day).unwrap_or_default().into())],
        ),
    };
    let kept = match copy.deleted_on {
        Some(on) => speech::say_with("copy-line-deleted", &[("day", day(on).into())]),
        None => speech::say("copy-line-kept"),
    };

    [frozen, open, kept].join(" · ")
}
