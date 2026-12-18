use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::act::{Act, Here};
use crate::copy_button::copy_button;
use crate::dialog;
use crate::guests::invite_by_email;
use crate::guests::known_guests;
use crate::guests::known_guests::KnownGuests;
use crate::guests::model::GuestInvitation;
use crate::guests::row_menu;
use crate::guests::service;
use crate::guests::who_joined;
use crate::guests::who_joined::WhoJoined;
use crate::http::ApiError;
use crate::icons;
use crate::icons::Icon;
use crate::moment;
use crate::problem;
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
    menu: RwSignal<Option<String>>,
    mailing_again: Act<String>,
    failed: RwSignal<Option<ApiError>>,
}

impl Invitations {
    fn of(copy: ReadingCopyId) -> Self {
        let listed = RwSignal::new(None);
        let failed = RwSignal::new(None);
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
                    _ = failed.try_set(Some(failure));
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
                Err(failure) => _ = self.failed.try_set(Some(failure)),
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

    /// Withdraws a link, and marks it so in the list held here, as the server's list catches up only a moment later.
    fn withdraw(self, invitation: String) {
        self.failed.set(None);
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
                Err(failure) => _ = self.failed.try_set(Some(failure)),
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
    let joined = WhoJoined::of(copy.clone());
    let known = KnownGuests::of(copy.clone(), named.clone());
    let invitations = Invitations::of(copy);
    let clicking_away = window_event_listener(ev::click, move |_| {
        invitations.menu.set(None);
        joined.menu.set(None);
        known.menu.set(None);
    });
    on_cleanup(move || clicking_away.remove());
    let tab = RwSignal::new(Tab::Links);
    let title = Signal::derive(move || match invitations.making.get() {
        Making::Link => speech::say("links-new-title"),
        Making::ByEmail => speech::say("invite-title"),
        Making::Nothing => known.removing_title().unwrap_or_else(|| {
            let mut told = FluentArgs::new();
            told.set("copy", named.clone());
            speech::say_with("links-title", &told)
        }),
    });
    let removing = Memo::new(move |_| known.removing_title().is_some());

    dialog::modal(
        title,
        "links-dialog",
        close,
        (
            move || invitations.failed.get().map(problem::problem),
            move || joined.failed.get().map(problem::problem),
            move || known.failed.get().map(problem::problem),
            move || match (invitations.making.get(), removing.get(), tab.get()) {
                (Making::Link, _, _) => new_link(invitations).into_any(),
                (Making::ByEmail, _, _) => invite_by_email::invite_by_email(
                    invitations.copy.get_value(),
                    known,
                    move |made| invitations.invited(made),
                    move || invitations.making.set(Making::Nothing),
                    invitations.failed,
                )
                .into_any(),
                (Making::Nothing, true, _) => known_guests::removing(known).into_any(),
                (Making::Nothing, false, Tab::Links) => (
                    tabs(tab, invitations, joined, known),
                    listed(invitations, close),
                )
                    .into_any(),
                (Making::Nothing, false, Tab::WhoJoined) => (
                    tabs(tab, invitations, joined, known),
                    who_joined::who_joined(joined, invitations.mails.into()),
                    closing(close),
                )
                    .into_any(),
                (Making::Nothing, false, Tab::KnownGuests) => (
                    tabs(tab, invitations, joined, known),
                    known_guests::known_guests(known, move |made| invitations.added(made)),
                    closing(close),
                )
                    .into_any(),
            },
        ),
    )
}

/// The dialog's lists, each with how many it holds once that is known.
fn tabs(
    tab: RwSignal<Tab>,
    invitations: Invitations,
    joined: WhoJoined,
    known: KnownGuests,
) -> impl IntoView {
    let choice =
        move |shown: Tab, key: &'static str, short: &'static str, count: Signal<Option<usize>>| {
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
        };

    html::div().class("links-tabsrow").child((
        html::div().class("links-tabs").role("tablist").child((
            choice(
                Tab::Links,
                "links-tab",
                "links-tab-short",
                Signal::derive(move || {
                    invitations
                        .listed
                        .with(|listed| listed.as_ref().map(Vec::len))
                }),
            ),
            choice(
                Tab::WhoJoined,
                "joined-tab",
                "joined-tab-short",
                Signal::derive(move || joined.count()),
            ),
            choice(
                Tab::KnownGuests,
                "known-tab",
                "known-tab-short",
                Signal::derive(move || known.count()),
            ),
        )),
        move || (tab.get() == Tab::Links).then(|| making(invitations)),
    ))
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
                            .map(|invitation| an_invitation(invitation, invitations))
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
fn an_invitation(invitation: GuestInvitation, invitations: Invitations) -> impl IntoView {
    let joined = {
        let mut told = FluentArgs::new();
        told.set("joined", invitation.joined);
        if invitation.awaits_its_person() {
            speech::say("links-for-one")
        } else {
            match invitation.meant.at_most() {
                Some(at_most) => {
                    told.set("at_most", at_most);
                    speech::say_with("links-joined-of", &told)
                }
                None => speech::say_with("links-joined", &told),
            }
        }
    };
    let named = invitation
        .meant
        .named()
        .map(str::to_owned)
        .unwrap_or_else(|| speech::say("joined-former-account"));
    let day = |key: &'static str, at| {
        let mut told = FluentArgs::new();
        told.set("day", moment::human_day(at));
        speech::say_with(key, &told)
    };
    let address = invitation.token.as_ref().map(|token| {
        format!(
            "{}{}",
            window().location().origin().unwrap_or_default(),
            route::shared_link(token)
        )
    });
    let copied = address
        .clone()
        .filter(|_| !invitation.meant.is_told_by_a_notice());
    let id = invitation.id.clone();
    let asked = Memo::new(move |_| {
        invitations
            .asking
            .get()
            .filter(|asked| asked.invitation == id)
            .map(|asked| asked.question)
    });
    let invitation_id = StoredValue::new(invitation.id.clone());
    let address_named = named.clone();
    let acting = Acting {
        invitation: invitation.id.clone(),
        named: named.clone(),
        may_be_mailed_again: invitation.awaits_its_person(),
    };

    html::li()
        .class("link")
        .class(("withdrawn", !invitation.stands()))
        .child((
            html::div().class("what").child((
                html::b().child(named),
                html::div().class("facts").child((
                    html::span()
                        .class("chip")
                        .class(("full", invitation.is_full()))
                        .child(joined),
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
                            .child(day("links-withdrawn-on", at)),
                        None => html::span()
                            .class("chip")
                            .child(day("links-made", invitation.issued_at)),
                    },
                )),
            )),
            address.is_some().then_some(move || match asked.get() {
                None => acts(acting.clone(), copied.clone(), invitations).into_any(),
                Some(Question::Withdraw) => html::div()
                    .class("acts asked")
                    .child((
                        html::p().child(speech::said("links-withdraw-asked")),
                        html::button()
                            .r#type("button")
                            .on(ev::click, move |_| invitations.asking.set(None))
                            .child(speech::said("links-keep")),
                        html::button()
                            .r#type("button")
                            .class("danger")
                            .on(ev::click, move |_| {
                                invitations.withdraw(invitation_id.get_value())
                            })
                            .child(speech::said("links-withdraw-confirm")),
                    ))
                    .into_any(),
                Some(Question::MailAgain) => {
                    let mut told = FluentArgs::new();
                    told.set("address", address_named.clone());
                    html::div()
                        .class("acts asked")
                        .child((
                            html::p().child(speech::say_with("links-mail-again-asked", &told)),
                            html::button()
                                .r#type("button")
                                .on(ev::click, move |_| invitations.asking.set(None))
                                .child(speech::said("share-cancel")),
                            html::button()
                                .r#type("button")
                                .class("primary")
                                .on(ev::click, move |_| {
                                    invitations.asking.set(None);
                                    invitations.mailing_again.start(invitation_id.get_value());
                                })
                                .child(speech::said("links-mail-again-confirm")),
                        ))
                        .into_any()
                }
            }),
        ))
}

/// What a link's actions need to know of it: which it is, what it is called,
/// and whether it may be mailed again.
#[derive(Clone)]
struct Acting {
    invitation: String,
    named: String,
    may_be_mailed_again: bool,
}

/// What may be done with a link that works: its address copied, unless only the account it was made for
/// may follow it, mailed again where it was made for an address nobody joined from yet, and withdrawn, asked first.
/// On a narrow screen, all but the copying go into a menu of their own.
fn acts(acting: Acting, address: Option<String>, invitations: Invitations) -> impl IntoView {
    let invitation = StoredValue::new(acting.invitation.clone());
    let ask = move |question: Question| {
        invitations.asking.set(Some(Asked {
            invitation: invitation.get_value(),
            question,
        }))
    };
    let open = Memo::new(move |_| {
        invitation.with_value(|invitation| invitations.menu.get().as_ref() == Some(invitation))
    });
    let mut told = FluentArgs::new();
    told.set("link", acting.named.clone());
    let labelled = speech::say_with("links-more", &told);

    html::div()
        .class("acts")
        .on(ev::click, |event| event.stop_propagation())
        .child((
            address.map(|address| copy_button("links-copy", address)),
            acting.may_be_mailed_again.then(|| {
                html::button()
                    .r#type("button")
                    .class("wide")
                    .attr("aria-busy", move || {
                        invitation
                            .with_value(|invitation| invitations.mailing_again.busy_on(invitation))
                    })
                    .on(ev::click, move |_| ask(Question::MailAgain))
                    .child(speech::said("links-mail-again"))
            }),
            html::button()
                .r#type("button")
                .class("quiet wide")
                .on(ev::click, move |_| ask(Question::Withdraw))
                .child(speech::said("links-withdraw")),
            row_menu::row_menu(
                labelled,
                open,
                move || {
                    invitations.menu.update(|menu| {
                        *menu = invitation.with_value(|invitation| {
                            (menu.as_ref() != Some(invitation)).then(|| invitation.clone())
                        })
                    })
                },
                move || {
                    let item = move |label: &'static str, danger: bool, question: Question| {
                        row_menu::row_menu_item(label, danger, move || {
                            invitations.menu.set(None);
                            ask(question);
                        })
                    };
                    (
                        acting
                            .may_be_mailed_again
                            .then(|| item("links-mail-again", false, Question::MailAgain)),
                        item("links-withdraw", true, Question::Withdraw),
                    )
                },
            ),
        ))
}

/// A new link: what it is for, how many may join through it, and the password it asks, if any.
fn new_link(invitations: Invitations) -> impl IntoView {
    let purpose = RwSignal::new(String::new());
    let limited = RwSignal::new(false);
    let at_most = RwSignal::new("5".to_owned());
    let asking_password = RwSignal::new(false);
    let password = RwSignal::new(String::new());
    let limit = move || {
        limited
            .get()
            .then(|| at_most.with(|written| written.trim().parse::<u32>().ok()))
    };
    let ready = Memo::new(move |_| {
        !purpose.with(|written| written.trim().is_empty())
            && limit() != Some(None)
            && limit().flatten() != Some(0)
            && (!asking_password.get() || !password.with(String::is_empty))
    });
    let making = Action::new_local(move |_: &()| {
        let copy = invitations.copy.get_value();
        let purpose = purpose.get_untracked();
        let at_most = limit().flatten();
        let password = asking_password
            .get_untracked()
            .then(|| password.get_untracked());

        async move {
            match service::issue_invitation(&copy, purpose.trim(), at_most, password).await {
                Ok(made) => invitations.made(made),
                Err(failure) => invitations.failed.set(Some(failure)),
            }
        }
    });

    html::div().class("new-link").child((
        html::label().class("field").child((
            html::span()
                .class("label")
                .child(speech::said("links-purpose")),
            html::input()
                .r#type("text")
                .prop("value", move || purpose.get())
                .on(ev::input, move |event| {
                    purpose.set(event_target_value(&event))
                }),
            html::span()
                .class("hint")
                .child(speech::said("links-purpose-hint")),
        )),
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
                    .prop("value", move || at_most.get())
                    .on(ev::input, move |event| {
                        at_most.set(event_target_value(&event))
                    }),
            )),
            html::span()
                .class("hint")
                .child(speech::said("links-counted")),
        )),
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
                            .prop("value", move || password.get())
                            .on(ev::input, move |event| {
                                password.set(event_target_value(&event))
                            }),
                        html::span()
                            .class("hint")
                            .child(speech::said("links-password-once")),
                    )
                })
            },
        )),
        html::p().class("hint").child(speech::said("links-until")),
        html::div().class("dialog-actions").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| invitations.making.set(Making::Nothing))
                .child(speech::said("share-cancel")),
            html::button()
                .r#type("button")
                .class("primary")
                .disabled(move || !ready.get())
                .attr("aria-busy", move || {
                    making.pending().get().then_some("true")
                })
                .on(ev::click, move |_| _ = making.dispatch(()))
                .child(speech::said("links-make")),
        )),
    ))
}
