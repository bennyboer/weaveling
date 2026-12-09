use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::act::{Act, Here};
use crate::copy_button::copy_button;
use crate::dialog;
use crate::guests::invite_by_email;
use crate::guests::model::GuestInvitation;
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

/// Which of the dialog's two lists is shown: the links, or who joined through them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Links,
    WhoJoined,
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

/// How the last invitations by email went: how many were made, and how many of their mails did not go out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Invited {
    count: usize,
    unmailed: usize,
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
                match service::mail_again(&invitation).await {
                    Ok(mailed) => {
                        _ = listed.try_update(|listed| mailed_again(listed, &invitation, mailed))
                    }
                    Err(failure) => _ = failed.try_set(Some(failure)),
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
    /// and tells how their mail went.
    fn invited(self, made: Vec<GuestInvitation>) {
        let unmailed = made
            .iter()
            .filter(|invitation| invitation.mailed == Some(false))
            .count();
        self.invited.set(Some(Invited {
            count: made.len(),
            unmailed,
        }));
        self.listed.update(|listed| {
            let listed = listed.get_or_insert_with(Vec::new);
            listed.splice(0..0, made);
        });
        self.making.set(Making::Nothing);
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
    let invitations = Invitations::of(copy);
    let clicking_away = window_event_listener(ev::click, move |_| invitations.menu.set(None));
    on_cleanup(move || clicking_away.remove());
    let tab = RwSignal::new(Tab::Links);
    let title = Signal::derive(move || match invitations.making.get() {
        Making::Link => speech::say("links-new-title"),
        Making::ByEmail => speech::say("invite-title"),
        Making::Nothing => {
            let mut told = FluentArgs::new();
            told.set("copy", named.clone());
            speech::say_with("links-title", &told)
        }
    });

    dialog::modal(
        title,
        "links-dialog",
        close,
        (
            move || invitations.failed.get().map(problem::problem),
            move || joined.failed.get().map(problem::problem),
            move || match (invitations.making.get(), tab.get()) {
                (Making::Link, _) => new_link(invitations).into_any(),
                (Making::ByEmail, _) => invite_by_email::invite_by_email(
                    invitations.copy.get_value(),
                    move |made| invitations.invited(made),
                    move || invitations.making.set(Making::Nothing),
                    invitations.failed,
                )
                .into_any(),
                (Making::Nothing, Tab::Links) => {
                    (tabs(tab, invitations, joined), listed(invitations, close)).into_any()
                }
                (Making::Nothing, Tab::WhoJoined) => (
                    tabs(tab, invitations, joined),
                    who_joined::who_joined(joined, invitations.mails.into()),
                    closing(close),
                )
                    .into_any(),
            },
        ),
    )
}

/// The dialog's two lists, each with how many it holds once that is known.
fn tabs(tab: RwSignal<Tab>, invitations: Invitations, joined: WhoJoined) -> impl IntoView {
    let choice = move |shown: Tab, key: &'static str, count: Signal<Option<usize>>| {
        html::button()
            .r#type("button")
            .role("tab")
            .attr("aria-selected", move || (tab.get() == shown).to_string())
            .class(("here", move || tab.get() == shown))
            .on(ev::click, move |_| tab.set(shown))
            .child(move || {
                let mut told = FluentArgs::new();
                told.set("count", count.get().unwrap_or(0));
                speech::say_with(key, &told)
            })
    };

    html::div().class("links-tabsrow").child((
        html::div().class("links-tabs").role("tablist").child((
            choice(
                Tab::Links,
                "links-tab",
                Signal::derive(move || {
                    invitations
                        .listed
                        .with(|listed| listed.as_ref().map(Vec::len))
                }),
            ),
            choice(
                Tab::WhoJoined,
                "joined-tab",
                Signal::derive(move || joined.count()),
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
        move || invitations.invited.get().map(how_the_mail_went),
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

/// Marks a link in the list held here as mailed again, or not, as the server's list does not tell it.
fn mailed_again(listed: &mut Option<Vec<GuestInvitation>>, invitation: &str, mailed: bool) {
    if let Some(held) = listed
        .iter_mut()
        .flatten()
        .find(|held| held.id == invitation)
    {
        held.mailed = Some(mailed);
    }
}

/// How the last invitations by email went: all mailed, or how many are left to send by hand.
fn how_the_mail_went(invited: Invited) -> impl IntoView {
    let mut told = FluentArgs::new();
    let said = match invited.unmailed {
        0 => {
            told.set("count", invited.count);
            speech::say_with("invited-all", &told)
        }
        unmailed => {
            told.set("unmailed", unmailed);
            speech::say_with("invited-not-all", &told)
        }
    };

    html::p()
        .class("links-invited")
        .class(("unmailed", invited.unmailed > 0))
        .role("status")
        .child(said)
}

/// One link: what it is for, or the address it was made for, how many joined, whether its mail went out,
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
    let named = invitation.meant.named().to_owned();
    let unmailed = invitation.mailed == Some(false);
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
        unmailed,
    };

    html::li()
        .class("link")
        .class(("withdrawn", !invitation.stands()))
        .child((
            html::div().class("what").child((
                html::b().child(named),
                html::div().class("facts").child((
                    invitation.mailed.map(|mailed| {
                        html::span()
                            .class("chip")
                            .class(("mailed", mailed))
                            .class(("unmailed", !mailed))
                            .child(match mailed {
                                true => speech::say("links-mailed"),
                                false => speech::say("links-not-mailed"),
                            })
                    }),
                    html::span()
                        .class("chip")
                        .class(("full", invitation.is_full()))
                        .child(joined),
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
            address.map(|address| {
                move || match asked.get() {
                    None => acts(acting.clone(), address.clone(), invitations).into_any(),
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
                }
            }),
        ))
}

/// What a link's actions need to know of it: which it is, what it is called,
/// whether it may be mailed again, and whether its mail did not go out.
#[derive(Clone)]
struct Acting {
    invitation: String,
    named: String,
    may_be_mailed_again: bool,
    unmailed: bool,
}

/// What may be done with a link that works: its address copied, mailed again where it was made for an address
/// nobody joined from yet, and withdrawn, asked first.
/// On a narrow screen, all but the copying go into a menu of their own.
fn acts(acting: Acting, address: String, invitations: Invitations) -> impl IntoView {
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
        .class(("unmailed", acting.unmailed))
        .on(ev::click, |event| event.stop_propagation())
        .child((
            copy_button("links-copy", address),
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
            html::div().class("narrow").child((
                html::button()
                    .r#type("button")
                    .class("menu-button")
                    .attr("aria-label", labelled.clone())
                    .attr("title", labelled)
                    .attr("aria-haspopup", "menu")
                    .attr("aria-expanded", move || open.get().to_string())
                    .on(ev::click, move |_| {
                        invitations.menu.update(|menu| {
                            *menu = invitation.with_value(|invitation| {
                                (menu.as_ref() != Some(invitation)).then(|| invitation.clone())
                            })
                        })
                    })
                    .child(icons::mark(Icon::More)),
                move || {
                    open.get().then(|| {
                        let item = move |label: &'static str, danger: bool, question: Question| {
                            html::button()
                                .r#type("button")
                                .role("menuitem")
                                .class(("danger", danger))
                                .on(ev::click, move |_| {
                                    invitations.menu.set(None);
                                    ask(question);
                                })
                                .child(speech::said(label))
                        };
                        html::div().class("menu").role("menu").child((
                            acting
                                .may_be_mailed_again
                                .then(|| item("links-mail-again", false, Question::MailAgain)),
                            item("links-withdraw", true, Question::Withdraw),
                        ))
                    })
                },
            )),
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
                html::button()
                    .r#type("button")
                    .class(("here", move || !limited.get()))
                    .attr("aria-pressed", move || (!limited.get()).to_string())
                    .on(ev::click, move |_| limited.set(false))
                    .child(speech::said("links-anyone")),
                html::button()
                    .r#type("button")
                    .class(("here", move || limited.get()))
                    .attr("aria-pressed", move || limited.get().to_string())
                    .on(ev::click, move |_| limited.set(true))
                    .child(speech::said("links-at-most")),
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
