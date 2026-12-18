use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};
use time::OffsetDateTime;

use crate::act::{Act, Here};
use crate::dialog;
use crate::guests::invite_by_email;
use crate::guests::known_guests;
use crate::guests::known_guests::KnownGuests;
use crate::guests::model::GuestInvitation;
use crate::guests::row_menu;
use crate::guests::service;
use crate::guests::who_joined;
use crate::guests::who_joined::WhoJoined;
use crate::icons;
use crate::icons::Icon;
use crate::moment;
use crate::problem::Refused;
use crate::readings::reading_copies::ReadingCopyId;
use crate::route;
use crate::speech;

/// Which of the dialog's lists is shown: the links, who joined through them,
/// or whom the project may invite again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Links,
    WhoJoined,
    KnownGuests,
}

/// How many working links are listed before "Show all" unfolds the rest.
const SHOWN_AT_FIRST: usize = 4;

/// What a link's row asks before it is done: whether to withdraw it, or to mail it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Question {
    Withdraw,
    MailAgain,
}

/// The link whose row asks something, and what.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    invitation: String,
    question: Question,
}

/// What the dialog shows in place of the lists: nothing, a new link being made, or guests being invited by email.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Making {
    Nothing,
    Link,
    ByEmail,
}

/// How many invitations by email were made last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Invited {
    count: usize,
}

/// A copy's links as the dialog holds them: listed once asked for, the rest unfolded or not,
/// what is being made, whether guests may be invited by email and how the last invitations went,
/// which one is asked about before it is withdrawn, and what last failed.
#[derive(Clone, Copy)]
struct Invitations {
    copy: StoredValue<ReadingCopyId>,
    listed: RwSignal<Option<Vec<GuestInvitation>>>,
    showing_all: RwSignal<bool>,
    making: RwSignal<Making>,
    mails: RwSignal<bool>,
    invited: RwSignal<Option<Invited>>,
    asking: RwSignal<Option<Asked>>,
    /// The link whose row menu is open, if any.
    menu: RwSignal<Option<String>>,
    mailing_again: Act<String>,
    failed: Refused,
}

impl Invitations {
    fn of(copy: ReadingCopyId) -> Self {
        let listed = RwSignal::new(None);
        let failed = Refused::new();
        let invitations = Self {
            copy: StoredValue::new(copy),
            listed,
            showing_all: RwSignal::new(false),
            making: RwSignal::new(Making::Nothing),
            mails: RwSignal::new(false),
            invited: RwSignal::new(None),
            asking: RwSignal::new(None),
            menu: RwSignal::new(None),
            mailing_again: Act::new(move |invitation: String, _: Here| async move {
                if let Err(failure) = service::mail_again(&invitation).await {
                    failed.tell(failure);
                }
            }),
            failed,
        };
        invitations.asked();

        invitations
    }

    fn asked(self) {
        let copy = self.copy.get_value();
        task::spawn_local(async move {
            match service::invitations_to(&copy).await {
                Ok(listed) => _ = self.listed.try_set(Some(listed)),
                Err(failure) => self.failed.tell(failure),
            }
        });
        task::spawn_local(async move {
            if let Ok(mails) = service::mails_guests().await {
                _ = self.mails.try_set(mails);
            }
        });
    }

    /// The links shown: the newest few that work, or all of them once unfolded.
    fn shown(self) -> Vec<GuestInvitation> {
        let all = self.listed.get().unwrap_or_default();
        if self.showing_all.get() {
            return all;
        }

        all.into_iter()
            .filter(GuestInvitation::stands)
            .take(SHOWN_AT_FIRST)
            .collect()
    }

    /// How many there are in all, and how many of them are withdrawn, where some are not shown.
    fn folded(self) -> Option<(usize, usize)> {
        if self.showing_all.get() {
            return None;
        }
        let all = self.listed.get().unwrap_or_default();
        let withdrawn = all.iter().filter(|invitation| !invitation.stands()).count();

        (all.len() > self.shown().len()).then_some((all.len(), withdrawn))
    }

    /// Puts a link just made on top of the list held here, as the server's list catches up only a moment later.
    fn made(self, invitation: GuestInvitation) {
        self.listed
            .update(|listed| listed.get_or_insert_with(Vec::new).insert(0, invitation));
        self.invited.set(None);
        self.making.set(Making::Nothing);
    }

    /// Puts the links just made for addresses on top of the list held here, in the order they were given,
    /// and tells they are on their way.
    fn invited(self, made: Vec<GuestInvitation>) {
        self.invited.set(Some(Invited { count: made.len() }));
        self.added(made);
        self.making.set(Making::Nothing);
    }

    /// Puts links just made on top of the list held here, in the order they were given.
    fn added(self, made: Vec<GuestInvitation>) {
        self.listed.update(|listed| {
            let listed = listed.get_or_insert_with(Vec::new);
            listed.splice(0..0, made);
        });
    }

    /// Closes any row menu.
    fn close_menu(self) {
        self.menu.set(None);
    }

    /// Opens a link's row menu, or closes it where it is open.
    fn turn_menu(self, invitation: &str) {
        self.menu.update(|menu| {
            *menu = (menu.as_deref() != Some(invitation)).then(|| invitation.to_owned());
        });
    }

    fn menu_open_for(self, invitation: &str) -> bool {
        self.menu.with(|menu| menu.as_deref() == Some(invitation))
    }

    fn ask(self, invitation: String, question: Question) {
        self.asking.set(Some(Asked {
            invitation,
            question,
        }));
    }

    /// Asks nothing more about any link.
    fn stop_asking(self) {
        self.asking.set(None);
    }

    /// What a link's row asks, if anything.
    fn asked_of(self, invitation: &str) -> Option<Question> {
        self.asking.with(|asking| {
            asking
                .as_ref()
                .filter(|asked| asked.invitation == invitation)
                .map(|asked| asked.question)
        })
    }

    /// Mails a link again, once that was asked.
    fn mail_again(self, invitation: String) {
        self.asking.set(None);
        self.mailing_again.start(invitation);
    }

    /// Withdraws a link, and marks it so in the list held here, as the server's list catches up only a moment later.
    fn withdraw(self, invitation: String) {
        self.failed.clear();
        task::spawn_local(async move {
            match service::withdraw(&invitation).await {
                Ok(()) => {
                    _ = self.asking.try_set(None);
                    _ = self.listed.try_update(|listed| {
                        if let Some(withdrawn) = listed
                            .iter_mut()
                            .flatten()
                            .find(|held| held.id == invitation)
                        {
                            withdrawn.withdrawn_at = Some(moment::now());
                            withdrawn.token = None;
                        }
                        if let Some(listed) = listed {
                            listed.sort_by_key(|held| !held.stands());
                        }
                    });
                }
                Err(failure) => self.failed.tell(failure),
            }
        });
    }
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
                speech::say_with("links-title", &told)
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
            (Making::ByEmail, _, _) => invite_by_email::invite_by_email(
                invitations.copy.get_value(),
                known,
                move |made| invitations.invited(made),
                move || invitations.making.set(Making::Nothing),
                invitations.failed,
            )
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
                    speech::say_with(key, &told)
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
                    .child(speech::say_with("links-show-all", &told))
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
        .child(speech::say_with("invited", &told))
}

/// One link: what it is for, or the address it was made for, how many joined,
/// whether it asks a password and when it was made; while it works, its address copied and its withdrawal,
/// asked about first.
#[derive(Clone, Copy)]
struct LinkRow {
    invitation: StoredValue<GuestInvitation>,
    /// What the link is called: what it is for, the address it was made for, or that its account is gone.
    named: StoredValue<String>,
    invitations: Invitations,
    asked: Memo<Option<Question>>,
}

impl LinkRow {
    fn of(invitation: GuestInvitation, invitations: Invitations) -> Self {
        let named = invitation
            .meant
            .named()
            .map(str::to_owned)
            .unwrap_or_else(|| speech::say("joined-former-account"));
        let id = StoredValue::new(invitation.id.clone());

        Self {
            invitation: StoredValue::new(invitation),
            named: StoredValue::new(named),
            invitations,
            asked: Memo::new(move |_| id.with_value(|id| invitations.asked_of(id))),
        }
    }

    fn id(self) -> String {
        self.invitation
            .with_value(|invitation| invitation.id.clone())
    }

    fn ask(self, question: Question) {
        self.invitations.ask(self.id(), question);
    }

    /// Whether it was made for an address nobody joined from yet, so it may be mailed again.
    fn may_be_mailed_again(self) -> bool {
        self.invitation
            .with_value(GuestInvitation::awaits_its_person)
    }

    /// The address to follow, while the link works.
    fn address(self) -> Option<String> {
        self.invitation.with_value(|invitation| {
            invitation.token.as_ref().map(|token| {
                format!(
                    "{}{}",
                    window().location().origin().unwrap_or_default(),
                    route::shared_link(token)
                )
            })
        })
    }

    fn view(self) -> impl IntoView {
        let address = self.address();
        let works = address.is_some();
        let copied = address.filter(|_| {
            self.invitation
                .with_value(|invitation| !invitation.meant.is_told_by_a_notice())
        });
        let copied = StoredValue::new(copied);
        let stands = self.invitation.with_value(GuestInvitation::stands);

        html::li()
            .class("link")
            .class(("withdrawn", !stands))
            .child((
                self.what(),
                works.then_some(move || match self.asked.get() {
                    None => self.acts(copied.get_value()).into_any(),
                    Some(Question::Withdraw) => self.withdrawal_asked().into_any(),
                    Some(Question::MailAgain) => self.mailing_again_asked().into_any(),
                }),
            ))
    }

    /// What it is called, and the facts about it.
    fn what(self) -> impl IntoView {
        self.invitation.with_value(|invitation| {
            html::div().class("what").child((
                html::b().child(self.named.get_value()),
                html::div().class("facts").child((
                    html::span()
                        .class("chip")
                        .class(("full", invitation.is_full()))
                        .child(crate::guests::links::joined_through(invitation)),
                    invitation.meant.is_for_a_known_guest().then(|| {
                        html::span()
                            .class("chip")
                            .child(speech::said("links-known"))
                    }),
                    invitation.meant.is_told_by_a_notice().then(|| {
                        html::span()
                            .class("chip")
                            .child(speech::said("links-told-by-notice"))
                    }),
                    invitation.asks_password.then(|| {
                        html::span()
                            .class("chip")
                            .child(speech::said("links-password"))
                    }),
                    match invitation.withdrawn_at {
                        Some(at) => html::span()
                            .class("chip gone")
                            .child(crate::guests::links::day("links-withdrawn-on", at)),
                        None => html::span().class("chip").child(crate::guests::links::day(
                            "links-made",
                            invitation.issued_at,
                        )),
                    },
                )),
            ))
        })
    }

    /// What may be done with a link that works: its address copied, unless only the account it was made for
    /// may follow it, mailed again where it was made for an address nobody joined from yet, and withdrawn, asked first.
    /// On a narrow screen, all but the copying go into a menu of their own.
    fn acts(self, address: Option<String>) -> impl IntoView {
        let open = Memo::new(move |_| self.invitations.menu_open_for(&self.id()));
        let mut told = FluentArgs::new();
        told.set("link", self.named.get_value());
        let labelled = speech::say_with("links-more", &told);

        html::div()
            .class("acts")
            .on(ev::click, |event| event.stop_propagation())
            .child((
                address.map(|address| crate::copy_button::copy_button("links-copy", address)),
                self.may_be_mailed_again().then(|| {
                    html::button()
                        .r#type("button")
                        .class("wide")
                        .attr("aria-busy", move || {
                            self.invitations.mailing_again.busy_on(&self.id())
                        })
                        .on(ev::click, move |_| self.ask(Question::MailAgain))
                        .child(speech::said("links-mail-again"))
                }),
                html::button()
                    .r#type("button")
                    .class("quiet wide")
                    .on(ev::click, move |_| self.ask(Question::Withdraw))
                    .child(speech::said("links-withdraw")),
                row_menu::row_menu(
                    labelled,
                    open,
                    move || self.invitations.turn_menu(&self.id()),
                    move || self.menu_items(),
                ),
            ))
    }

    fn menu_items(self) -> impl IntoView {
        let item = move |label: &'static str, danger: bool, question: Question| {
            row_menu::row_menu_item(label, danger, move || {
                self.invitations.close_menu();
                self.ask(question);
            })
        };

        (
            self.may_be_mailed_again()
                .then(|| item("links-mail-again", false, Question::MailAgain)),
            item("links-withdraw", true, Question::Withdraw),
        )
    }

    fn withdrawal_asked(self) -> impl IntoView {
        html::div().class("acts asked").child((
            html::p().child(speech::said("links-withdraw-asked")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.invitations.stop_asking())
                .child(speech::said("links-keep")),
            html::button()
                .r#type("button")
                .class("danger")
                .on(ev::click, move |_| self.invitations.withdraw(self.id()))
                .child(speech::said("links-withdraw-confirm")),
        ))
    }

    fn mailing_again_asked(self) -> impl IntoView {
        let mut told = FluentArgs::new();
        told.set("address", self.named.get_value());

        html::div().class("acts asked").child((
            html::p().child(speech::say_with("links-mail-again-asked", &told)),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.invitations.stop_asking())
                .child(speech::said("share-cancel")),
            html::button()
                .r#type("button")
                .class("primary")
                .on(ev::click, move |_| self.invitations.mail_again(self.id()))
                .child(speech::said("links-mail-again-confirm")),
        ))
    }
}

fn day(key: &'static str, at: OffsetDateTime) -> String {
    let mut told = FluentArgs::new();
    told.set("day", moment::human_day(at));

    speech::say_with(key, &told)
}

/// How many joined through a link, and how many may; or, for a link made for one person, that it is.
fn joined_through(invitation: &GuestInvitation) -> String {
    let mut told = FluentArgs::new();
    told.set("joined", invitation.joined);
    if invitation.awaits_its_person() {
        return speech::say("links-for-one");
    }
    match invitation.meant.at_most() {
        Some(at_most) => {
            told.set("at_most", at_most);
            speech::say_with("links-joined-of", &told)
        }
        None => speech::say_with("links-joined", &told),
    }
}

/// A new link: what it is for, how many may join through it, and the password it asks, if any.
#[derive(Clone, Copy)]
struct NewLink {
    invitations: Invitations,
    purpose: RwSignal<String>,
    /// Whether only so many may join through it.
    limited: RwSignal<bool>,
    /// How many may join, as written.
    at_most: RwSignal<String>,
    asking_password: RwSignal<bool>,
    password: RwSignal<String>,
    ready: Memo<bool>,
    making: Action<(), ()>,
}

impl NewLink {
    fn for_invitations(invitations: Invitations) -> Self {
        let purpose = RwSignal::new(String::new());
        let limited = RwSignal::new(false);
        let at_most = RwSignal::new("5".to_owned());
        let asking_password = RwSignal::new(false);
        let password = RwSignal::new(String::new());
        let ready = Memo::new(move |_| {
            let limit =
                at_most.with(|written| crate::guests::links::limit_of(limited.get(), written));
            purpose.with(|purpose| {
                password.with(|password| {
                    crate::guests::links::ready_to_make(
                        purpose,
                        limit,
                        asking_password.get(),
                        password,
                    )
                })
            })
        });
        let making = Action::new_local(move |(): &()| {
            let copy = invitations.copy.get_value();
            let purpose = purpose.get_untracked();
            let at_most = at_most
                .with_untracked(|written| {
                    crate::guests::links::limit_of(limited.get_untracked(), written)
                })
                .flatten();
            let password = asking_password
                .get_untracked()
                .then(|| password.get_untracked());

            async move {
                match service::issue_invitation(&copy, purpose.trim(), at_most, password).await {
                    Ok(made) => invitations.made(made),
                    Err(failure) => invitations.failed.tell(failure),
                }
            }
        });

        Self {
            invitations,
            purpose,
            limited,
            at_most,
            asking_password,
            password,
            ready,
            making,
        }
    }

    fn view(self) -> impl IntoView {
        html::div().class("new-link").child((
            self.purpose_field(),
            self.how_many_field(),
            self.password_field(),
            html::p().class("hint").child(speech::said("links-until")),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| {
                        self.invitations.making.set(Making::Nothing)
                    })
                    .child(speech::said("share-cancel")),
                html::button()
                    .r#type("button")
                    .class("primary")
                    .disabled(move || !self.ready.get())
                    .attr("aria-busy", move || {
                        self.making.pending().get().then_some("true")
                    })
                    .on(ev::click, move |_| _ = self.making.dispatch(()))
                    .child(speech::said("links-make")),
            )),
        ))
    }

    fn purpose_field(self) -> impl IntoView {
        html::label().class("field").child((
            html::span()
                .class("label")
                .child(speech::said("links-purpose")),
            html::input()
                .r#type("text")
                .prop("value", move || self.purpose.get())
                .on(ev::input, move |event| {
                    self.purpose.set(event_target_value(&event))
                }),
            html::span()
                .class("hint")
                .child(speech::said("links-purpose-hint")),
        ))
    }

    /// Whether anyone may join through it, or at most so many.
    fn how_many_field(self) -> impl IntoView {
        let limited = self.limited;

        html::fieldset().class("field").child((
            html::legend()
                .class("label")
                .child(speech::said("links-how-many")),
            html::div().class("seg").child((
                crate::button_group::button_group(
                    speech::said("links-how-many"),
                    (
                        crate::button_group::group_button(
                            Signal::derive(move || !limited.get()),
                            move || limited.set(false),
                            speech::said("links-anyone"),
                            None,
                        ),
                        crate::button_group::group_button(
                            Signal::derive(move || limited.get()),
                            move || limited.set(true),
                            speech::said("links-at-most"),
                            None,
                        ),
                    ),
                ),
                html::input()
                    .r#type("number")
                    .attr("min", "1")
                    .attr("aria-label", speech::said("links-at-most-count"))
                    .class(("unused", move || !limited.get()))
                    .disabled(move || !limited.get())
                    .prop("value", move || self.at_most.get())
                    .on(ev::input, move |event| {
                        self.at_most.set(event_target_value(&event))
                    }),
            )),
            html::span()
                .class("hint")
                .child(speech::said("links-counted")),
        ))
    }

    fn password_field(self) -> impl IntoView {
        let asking_password = self.asking_password;

        html::div().class("field").child((
            html::label().class("check").child((
                html::input()
                    .r#type("checkbox")
                    .prop("checked", move || asking_password.get())
                    .on(ev::change, move |event| {
                        asking_password.set(event_target_checked(&event))
                    }),
                speech::said("links-ask-password"),
            )),
            move || {
                asking_password.get().then(|| {
                    (
                        html::input()
                            .r#type("text")
                            .attr("autocomplete", "off")
                            .attr("aria-label", speech::said("links-password-field"))
                            .prop("value", move || self.password.get())
                            .on(ev::input, move |event| {
                                self.password.set(event_target_value(&event))
                            }),
                        html::span()
                            .class("hint")
                            .child(speech::said("links-password-once")),
                    )
                })
            },
        ))
    }
}

/// How many may join through a new link: anyone, at most so many as written, or none where what is written is no number.
fn limit_of(limited: bool, at_most: &str) -> Option<Option<u32>> {
    limited.then(|| at_most.trim().parse::<u32>().ok())
}

/// Whether a new link may be made: it says what it is for, at most a number of people above none may join,
/// and a password is given where one is asked.
fn ready_to_make(
    purpose: &str,
    limit: Option<Option<u32>>,
    asking_password: bool,
    password: &str,
) -> bool {
    !purpose.trim().is_empty()
        && limit != Some(None)
        && limit.flatten() != Some(0)
        && (!asking_password || !password.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_read_from_what_is_written_only_where_one_is_chosen() {
        // expect: anyone may join where no limit is chosen, whatever is written
        assert_eq!(limit_of(false, "abc"), None);
        // and: a chosen limit is the number written, or none where it is no number
        assert_eq!(limit_of(true, " 12 "), Some(Some(12)));
        assert_eq!(limit_of(true, "a dozen"), Some(None));
    }

    #[test]
    fn a_new_link_needs_a_purpose_a_limit_above_none_and_a_password_where_one_is_asked() {
        // expect: a purpose alone is enough
        assert!(ready_to_make("Book club", None, false, ""));
        // and: a blank purpose, a limit that is no number or none, or a missing password is not
        assert!(!ready_to_make("  ", None, false, ""));
        assert!(!ready_to_make("Book club", Some(None), false, ""));
        assert!(!ready_to_make("Book club", Some(Some(0)), false, ""));
        assert!(!ready_to_make("Book club", Some(Some(3)), true, ""));
        assert!(ready_to_make("Book club", Some(Some(3)), true, "secret"));
    }
}
