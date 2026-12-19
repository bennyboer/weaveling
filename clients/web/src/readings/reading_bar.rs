use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::members::roles::Roles;
use crate::readings::copy_tools;
use crate::readings::copy_tools::Changing;
use crate::readings::left_off::Progress;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::readings::share_dialog;
use crate::readings::sharing::ChosenAtFirst;
use crate::readings::switcher::Switcher;
use crate::shared::components::text_set_up::SetUp;
use crate::speech;

/// What the bar above the text is built for: the project, the reading copy read or none on the live work,
/// the copies to switch to, the copy chosen as it is listed, how the text reads, and how far a copy is read.
pub(crate) struct WhatIsRead {
    pub(crate) slug: String,
    pub(crate) reading_copy: Option<ReadingCopyId>,
    pub(crate) copies: LocalResource<Vec<ListedReadingCopy>>,
    pub(crate) chosen: RwSignal<Option<ListedReadingCopy>>,
    pub(crate) set_up: SetUp,
    pub(crate) progress: Option<Progress>,
}

/// The bar above the text: the switcher, which says what is read and when, and under it a bar on the right:
/// on a copy, watching it, for every member, and sharing it by links, for an owner or an author;
/// how the text reads, wherever it is read; and on a copy its menu, for every reader.
/// It also holds whether a new copy is being shared from it.
#[derive(Clone, Copy)]
pub(crate) struct ReadingBar {
    pub(crate) slug: StoredValue<String>,
    /// The reading copy read; none on the live work.
    pub(crate) reading_copy: Option<StoredValue<ReadingCopyId>>,
    pub(crate) copies: LocalResource<Vec<ListedReadingCopy>>,
    pub(crate) chosen: RwSignal<Option<ListedReadingCopy>>,
    set_up: SetUp,
    pub(crate) progress: Option<Progress>,
    /// Whether the dialog that makes a new copy is open.
    pub(crate) sharing: RwSignal<bool>,
    shares_by_link: Memo<bool>,
}

impl ReadingBar {
    pub(crate) fn of(read: WhatIsRead) -> Self {
        let roles = expect_context::<Roles>();
        let slug = StoredValue::new(read.slug);
        let chosen = read.chosen;

        Self {
            slug,
            reading_copy: read.reading_copy.map(StoredValue::new),
            copies: read.copies,
            chosen,
            set_up: read.set_up,
            progress: read.progress,
            sharing: RwSignal::new(false),
            shares_by_link: Memo::new(move |_| {
                chosen.with(Option::is_some)
                    && slug.with_value(|slug| roles.may_share_by_link(slug))
            }),
        }
    }

    pub(crate) fn reading_live(self) -> bool {
        self.reading_copy.is_none()
    }

    pub(crate) fn view(self) -> impl IntoView {
        let named = if self.reading_live() {
            "reading-live"
        } else {
            "copy-bar"
        };

        html::div().class("reading-bar").child((
            html::div()
                .class("what-is-read")
                .child(Switcher::in_bar(self).view()),
            html::div()
                .class("copy-bar")
                .role("toolbar")
                .attr("aria-label", speech::said(named))
                .child(self.tools()),
            move || {
                self.sharing.get().then(|| {
                    share_dialog::share_dialog(
                        self.slug.get_value(),
                        ChosenAtFirst::Work,
                        move || self.sharing.set(false),
                    )
                })
            },
        ))
    }

    /// What the bar on the right holds: watching a copy, sharing it by links, how the text reads, and the copy's menu.
    fn tools(self) -> impl IntoView {
        let tools = self.progress.map(|progress| {
            copy_tools::copy_tools(
                progress,
                Some(Changing {
                    slug: self.slug,
                    chosen: self.chosen,
                    copies: self.copies,
                }),
            )
        });
        let watching = self.reading_copy.map(|reading_copy| {
            crate::feedback::watching::watching_toggle(reading_copy.get_value())
        });

        (
            watching,
            move || {
                self.shares_by_link
                    .get()
                    .then(|| crate::readings::share_button::share_button(self.chosen))
            },
            crate::shared::components::text_set_up::set_up_button(self.set_up),
            tools,
        )
    }
}
