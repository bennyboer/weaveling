use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::act::{Act, Here};
use crate::guests::model::{JoinedGuest, Reached, Through};
use crate::guests::row_menu;
use crate::guests::service;
use crate::http::ApiError;
use crate::moment;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

/// What a guest's row asks before it is done: whether to shut them out, or to send them a new link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Question {
    ShutOut,
    SendLinkAgain,
}

/// The guest whose row asks something, and what.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    guest: String,
    question: Question,
}

/// Who joined a copy as the links dialog holds them: listed once asked for, whose row asks something,
/// whom a new link is being sent, and what last failed.
#[derive(Clone, Copy)]
pub(crate) struct WhoJoined {
    listed: RwSignal<Option<Vec<JoinedGuest>>>,
    asking: RwSignal<Option<Asked>>,
    pub(crate) menu: RwSignal<Option<String>>,
    sending_again: Act<String>,
    pub(crate) failed: RwSignal<Option<ApiError>>,
}

impl WhoJoined {
    pub(crate) fn of(copy: ReadingCopyId) -> Self {
        let listed = RwSignal::new(None);
        let failed = RwSignal::new(None);
        let joined = Self {
            listed,
            asking: RwSignal::new(None),
            menu: RwSignal::new(None),
            sending_again: Act::new(move |guest: String, _: Here| async move {
                match service::send_link_again(&guest).await {
                    Ok(sent) => _ = listed.try_update(|listed| sent_again(listed, &guest, sent)),
                    Err(failure) => _ = failed.try_set(Some(failure)),
                }
            }),
            failed,
        };
        task::spawn_local(async move {
            match service::guests_on(&copy).await {
                Ok(listed) => _ = joined.listed.try_set(Some(listed)),
                Err(failure) => _ = joined.failed.try_set(Some(failure)),
            }
        });

        joined
    }

    /// How many joined, once it is known.
    pub(crate) fn count(self) -> Option<usize> {
        self.listed.with(|listed| listed.as_ref().map(Vec::len))
    }

    /// Shuts someone out, or lets them back in, and marks it so in the list held here,
    /// as the server's list catches up only a moment later.
    fn shut_out(self, guest: String, shut: bool) {
        self.failed.set(None);
        task::spawn_local(async move {
            let done = match shut {
                true => service::shut_out(&guest).await,
                false => service::let_back_in(&guest).await,
            };
            match done {
                Ok(()) => {
                    _ = self.asking.try_set(None);
                    _ = self.listed.try_update(|listed| {
                        if let Some(changed) =
                            listed.iter_mut().flatten().find(|held| held.guest == guest)
                        {
                            changed.shut_out_at = shut.then(moment::now);
                        }
                    });
                }
                Err(failure) => _ = self.failed.try_set(Some(failure)),
            }
        });
    }

    fn ask(self, guest: &str, question: Question) {
        self.asking.set(Some(Asked {
            guest: guest.to_owned(),
            question,
        }));
    }
}

/// Marks a guest in the list held here as sent a new link, or not, as the server's list does not tell it.
fn sent_again(listed: &mut Option<Vec<JoinedGuest>>, guest: &str, sent: bool) {
    if let Some(held) = listed.iter_mut().flatten().find(|held| held.guest == guest) {
        held.sent_again = Some(sent);
    }
}

/// Who joined the copy: each one's name, the link they came through, when they joined and how they are reached;
/// sending one who left an address a new link, where guests are mailed, and shutting them out, each asked first,
/// or letting them back in.
pub(crate) fn who_joined(joined: WhoJoined, mails: Signal<bool>) -> impl IntoView {
    move || match joined.listed.get() {
        None => ().into_any(),
        Some(listed) => {
            if listed.is_empty() {
                return html::p()
                    .class("nothing-yet")
                    .child(speech::said("joined-none"))
                    .into_any();
            }

            html::ul()
                .class("links joined")
                .child(
                    listed
                        .into_iter()
                        .map(|guest| someone(guest, joined, mails))
                        .collect::<Vec<_>>(),
                )
                .into_any()
        }
    }
}

/// One who joined, with what may be done about them.
fn someone(guest: JoinedGuest, joined: WhoJoined, mails: Signal<bool>) -> impl IntoView {
    let day = |key: &'static str, at| {
        let mut told = FluentArgs::new();
        told.set("day", moment::human_day(at));
        speech::say_with(key, &told)
    };
    let name = guest
        .name
        .clone()
        .unwrap_or_else(|| speech::say("joined-former-account"));
    let through = match &guest.through {
        Through::Purpose(named) | Through::Address(named) => {
            let mut through = FluentArgs::new();
            through.set("purpose", named.clone());
            speech::say_with("joined-through", &through)
        }
        Through::Account => speech::say("links-told-by-notice"),
    };
    let reached = match guest.reached {
        Reached::WithAccount => "joined-with-account",
        Reached::ByEmail => "joined-by-email",
        Reached::NoWay => "joined-no-email",
    };
    let id = guest.guest.clone();
    let asked = Memo::new(move |_| {
        joined
            .asking
            .get()
            .filter(|asked| asked.guest == id)
            .map(|asked| asked.question)
    });
    let guest_id = StoredValue::new(guest.guest.clone());
    let mut asked_about = FluentArgs::new();
    asked_about.set("name", name.clone());
    let shutting_asked = speech::say_with("joined-shut-out-asked", &asked_about);
    let sending_asked = speech::say_with("joined-send-again-asked", &asked_about);
    let shut_out_at = guest.shut_out_at;
    let may_be_sent_again = guest.may_be_sent_link_again();
    let open =
        Memo::new(move |_| guest_id.with_value(|guest| joined.menu.get().as_ref() == Some(guest)));
    let labelled = speech::say_about("links-more", "link", &name);

    html::li()
        .class("link")
        .class(("shut-out", guest.is_shut_out()))
        .child((
            html::div().class("what").child((
                html::b().child(name),
                html::div().class("facts").child((
                    html::span().class("chip").child(through),
                    html::span()
                        .class("chip")
                        .child(day("joined-on", guest.joined_at)),
                    html::span().class("chip").child(speech::say(reached)),
                    guest.sent_again.map(|sent| {
                        html::span()
                            .class("chip")
                            .class(("mailed", sent))
                            .class(("unmailed", !sent))
                            .child(match sent {
                                true => speech::say("joined-sent-again"),
                                false => speech::say("joined-not-sent-again"),
                            })
                    }),
                    shut_out_at.map(|at| {
                        html::span()
                            .class("chip gone")
                            .child(day("joined-shut-out-on", at))
                    }),
                )),
            )),
            move || match (shut_out_at.is_some(), asked.get()) {
                (true, _) => html::div()
                    .class("acts")
                    .child(
                        html::button()
                            .r#type("button")
                            .on(ev::click, move |_| {
                                joined.shut_out(guest_id.get_value(), false)
                            })
                            .child(speech::said("joined-let-back-in")),
                    )
                    .into_any(),
                (false, None) => html::div()
                    .class("acts")
                    .on(ev::click, |event| event.stop_propagation())
                    .child((
                        (may_be_sent_again && mails.get()).then(|| {
                            html::button()
                                .r#type("button")
                                .class("wide")
                                .attr("aria-busy", move || {
                                    guest_id.with_value(|guest| joined.sending_again.busy_on(guest))
                                })
                                .on(ev::click, move |_| {
                                    guest_id.with_value(|guest| {
                                        joined.ask(guest, Question::SendLinkAgain)
                                    })
                                })
                                .child(speech::said("joined-send-again"))
                        }),
                        html::button()
                            .r#type("button")
                            .class("quiet wide")
                            .on(ev::click, move |_| {
                                guest_id.with_value(|guest| joined.ask(guest, Question::ShutOut))
                            })
                            .child(speech::said("joined-shut-out")),
                        row_menu::row_menu(
                            labelled.clone(),
                            open,
                            move || {
                                joined.menu.update(|menu| {
                                    *menu = guest_id.with_value(|guest| {
                                        (menu.as_ref() != Some(guest)).then(|| guest.clone())
                                    })
                                })
                            },
                            move || {
                                let item = move |label, danger, question| {
                                    row_menu::row_menu_item(label, danger, move || {
                                        joined.menu.set(None);
                                        guest_id.with_value(|guest| joined.ask(guest, question));
                                    })
                                };
                                (
                                    (may_be_sent_again && mails.get_untracked()).then(|| {
                                        item("joined-send-again", false, Question::SendLinkAgain)
                                    }),
                                    item("joined-shut-out", true, Question::ShutOut),
                                )
                            },
                        ),
                    ))
                    .into_any(),
                (false, Some(Question::ShutOut)) => html::div()
                    .class("acts asked")
                    .child((
                        html::p().child(shutting_asked.clone()),
                        html::button()
                            .r#type("button")
                            .on(ev::click, move |_| joined.asking.set(None))
                            .child(speech::said("joined-keep")),
                        html::button()
                            .r#type("button")
                            .class("danger")
                            .on(ev::click, move |_| {
                                joined.shut_out(guest_id.get_value(), true)
                            })
                            .child(speech::said("joined-shut-out-confirm")),
                    ))
                    .into_any(),
                (false, Some(Question::SendLinkAgain)) => html::div()
                    .class("acts asked")
                    .child((
                        html::p().child(sending_asked.clone()),
                        html::button()
                            .r#type("button")
                            .on(ev::click, move |_| joined.asking.set(None))
                            .child(speech::said("share-cancel")),
                        html::button()
                            .r#type("button")
                            .class("primary")
                            .on(ev::click, move |_| {
                                joined.asking.set(None);
                                joined.sending_again.start(guest_id.get_value());
                            })
                            .child(speech::said("joined-send-again-confirm")),
                    ))
                    .into_any(),
            },
        ))
}
