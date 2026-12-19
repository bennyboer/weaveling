use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::dialog;
use crate::guests::invitations::{Invitations, Invited, Making};
use crate::guests::invite_by_email;
use crate::guests::invite_by_email::ByEmail;
use crate::guests::known_guests;
use crate::guests::known_guests::KnownGuests;
use crate::guests::link_row::LinkRow;
use crate::guests::new_link::NewLink;
use crate::guests::who_joined;
use crate::guests::who_joined::WhoJoined;
use crate::icons;
use crate::icons::Icon;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

/// Which of the dialog's lists is shown: the links, who joined through them,
/// or whom the project may invite again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Links,
    WhoJoined,
    KnownGuests,
}

/// The links to a reading copy, for its project's owners and authors: those made, copied or withdrawn,
/// and a new one made, in place of the list while it is.
pub fn links_dialog(
    copy: ReadingCopyId,
    named: String,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    LinksDialog::on(copy, named, Callback::new(move |()| close())).view()
}

/// The links dialog, as `links_dialog` tells: its three lists, and which of them is shown.
#[derive(Clone, Copy)]
struct LinksDialog {
    invitations: Invitations,
    joined: WhoJoined,
    known: KnownGuests,
    /// The name of the copy the links lead to.
    named: StoredValue<String>,
    tab: RwSignal<Tab>,
    /// Whether someone's removal from the known guests is asked about, in place of the lists.
    removing: Memo<bool>,
    close: Callback<()>,
}

impl LinksDialog {
    fn on(reading_copy: ReadingCopyId, named: String, close: Callback<()>) -> Self {
        let joined = WhoJoined::of(reading_copy.clone());
        let known = KnownGuests::of(reading_copy.clone(), named.clone());
        let invitations = Invitations::of(reading_copy);
        let clicking_away = window_event_listener(ev::click, move |_| {
            invitations.close_menu();
            joined.close_menu();
            known.close_menu();
        });
        on_cleanup(move || clicking_away.remove());

        Self {
            invitations,
            joined,
            known,
            named: StoredValue::new(named),
            tab: RwSignal::new(Tab::Links),
            removing: Memo::new(move |_| known.removing_title().is_some()),
            close,
        }
    }

    /// The title: of what is being made, of the removal asked about, or else of the copy's links.
    fn title(self) -> String {
        match self.invitations.making.get() {
            Making::Link => speech::say("links-new-title"),
            Making::ByEmail => speech::say("invite-title"),
            Making::Nothing => self.known.removing_title().unwrap_or_else(|| {
                let mut told = FluentArgs::new();
                told.set("copy", self.named.get_value());
                speech::say_with_args("links-title", &told)
            }),
        }
    }

    fn view(self) -> impl IntoView {
        dialog::modal(
            Signal::derive(move || self.title()),
            "links-dialog",
            move || self.close.run(()),
            (
                self.invitations.failed.shown(),
                self.joined.failed.shown(),
                self.known.failed.shown(),
                move || self.shown(),
            ),
        )
    }

    /// What the dialog shows: what is being made, the removal asked about, or the list of the tab chosen.
    fn shown(self) -> AnyView {
        let (invitations, known) = (self.invitations, self.known);
        let close = move || self.close.run(());

        match (
            invitations.making.get(),
            self.removing.get(),
            self.tab.get(),
        ) {
            (Making::Link, _, _) => NewLink::for_invitations(invitations).view().into_any(),
            (Making::ByEmail, _, _) => invite_by_email::invite_by_email(ByEmail {
                reading_copy: invitations.copy.get_value(),
                known,
                invited: Callback::new(move |made| invitations.invited(made)),
                cancel: Callback::new(move |()| invitations.making.set(Making::Nothing)),
                failed: invitations.failed,
            })
            .into_any(),
            (Making::Nothing, true, _) => known_guests::removing(known).into_any(),
            (Making::Nothing, false, Tab::Links) => {
                (self.tabs(), listed(invitations, close)).into_any()
            }
            (Making::Nothing, false, Tab::WhoJoined) => (
                self.tabs(),
                who_joined::who_joined(self.joined, invitations.mails.into()),
                closing(close),
            )
                .into_any(),
            (Making::Nothing, false, Tab::KnownGuests) => (
                self.tabs(),
                known_guests::known_guests(known, move |made| invitations.added(made)),
                closing(close),
            )
                .into_any(),
        }
    }

    /// The dialog's lists, each with how many it holds once that is known.
    fn tabs(self) -> impl IntoView {
        let invitations = self.invitations;

        html::div().class("links-tabsrow").child((
            html::div().class("links-tabs").role("tablist").child((
                self.tab_for(
                    Tab::Links,
                    "links-tab",
                    "links-tab-short",
                    Signal::derive(move || {
                        invitations
                            .listed
                            .with(|listed| listed.as_ref().map(Vec::len))
                    }),
                ),
                self.tab_for(
                    Tab::WhoJoined,
                    "joined-tab",
                    "joined-tab-short",
                    Signal::derive(move || self.joined.count()),
                ),
                self.tab_for(
                    Tab::KnownGuests,
                    "known-tab",
                    "known-tab-short",
                    Signal::derive(move || self.known.count()),
                ),
            )),
            move || (self.tab.get() == Tab::Links).then(|| making(invitations)),
        ))
    }

    fn tab_for(
        self,
        shown: Tab,
        key: &'static str,
        short: &'static str,
        count: Signal<Option<usize>>,
    ) -> impl IntoView {
        let tab = self.tab;

        html::button()
            .r#type("button")
            .role("tab")
            .attr("aria-selected", move || (tab.get() == shown).to_string())
            .class(("here", move || tab.get() == shown))
            .on(ev::click, move |_| tab.set(shown))
            .child((
                html::span().class("long").child(move || {
                    let mut told = FluentArgs::new();
                    told.set("count", count.get().unwrap_or(0));
                    speech::say_with_args(key, &told)
                }),
                html::span().class("short").child(speech::said(short)),
                html::span()
                    .class("badge")
                    .child(move || count.get().unwrap_or(0).to_string()),
            ))
    }
}

/// The ways to new links, at the end of the tabs so they stay in place however long the list grows:
/// inviting by email, where the instance mails guests, and a new link to pass on by hand.
fn making(invitations: Invitations) -> impl IntoView {
    html::div().class("links-making").child((
        move || {
            invitations.mails.get().then(|| {
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| invitations.making.set(Making::ByEmail))
                    .child(speech::said("links-invite"))
            })
        },
        html::button()
            .r#type("button")
            .class("primary")
            .on(ev::click, move |_| invitations.making.set(Making::Link))
            .child((icons::mark(Icon::Plus), speech::said("links-new"))),
    ))
}

/// The way out of the dialog, below what it lists.
fn closing(close: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    html::div().class("dialog-actions").child(
        html::button()
            .r#type("button")
            .on(ev::click, move |_| close())
            .child(speech::said("links-close")),
    )
}

fn listed(
    invitations: Invitations,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    (
        html::p()
            .class("links-intro")
            .child(speech::said("links-intro")),
        move || invitations.invited.get().map(on_their_way),
        move || {
            let shown = invitations.shown();
            match invitations.listed.with(Option::is_some) && shown.is_empty() {
                true => html::p()
                    .class("nothing-yet")
                    .child(speech::said("links-none"))
                    .into_any(),
                false => html::ul()
                    .class("links")
                    .child(
                        shown
                            .into_iter()
                            .map(|invitation| LinkRow::of(invitation, invitations).view())
                            .collect::<Vec<_>>(),
                    )
                    .into_any(),
            }
        },
        move || {
            invitations.folded().map(|(count, withdrawn)| {
                let mut told = FluentArgs::new();
                told.set("count", count);
                told.set("withdrawn", withdrawn);

                html::button()
                    .r#type("button")
                    .class("links-more")
                    .attr("aria-expanded", "false")
                    .on(ev::click, move |_| invitations.showing_all.set(true))
                    .child(speech::say_with_args("links-show-all", &told))
            })
        },
        closing(close),
    )
}

/// That the last invitations by email are on their way.
fn on_their_way(invited: Invited) -> impl IntoView {
    let mut told = FluentArgs::new();
    told.set("count", invited.count);

    html::p()
        .class("links-invited")
        .role("status")
        .child(speech::say_with_args("invited", &told))
}
