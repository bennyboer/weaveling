use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::guests::model::{JoinedGuest, Reached};
use crate::guests::service;
use crate::http::ApiError;
use crate::moment;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

/// Who joined a copy as the links dialog holds them: listed once asked for, whom shutting out is asked about,
/// and what last failed.
#[derive(Clone, Copy)]
pub(crate) struct WhoJoined {
    listed: RwSignal<Option<Vec<JoinedGuest>>>,
    shutting_out: RwSignal<Option<String>>,
    pub(crate) failed: RwSignal<Option<ApiError>>,
}

impl WhoJoined {
    pub(crate) fn of(copy: ReadingCopyId) -> Self {
        let joined = Self {
            listed: RwSignal::new(None),
            shutting_out: RwSignal::new(None),
            failed: RwSignal::new(None),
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
                    _ = self.shutting_out.try_set(None);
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
}

/// Who joined the copy: each one's name, the link they came through, when they joined and how they are reached;
/// shutting them out, asked first, or letting them back in.
pub(crate) fn who_joined(joined: WhoJoined) -> impl IntoView {
    move || match joined.listed.get() {
        None => ().into_any(),
        Some(listed) if listed.is_empty() => html::p()
            .class("nothing-yet")
            .child(speech::said("joined-none"))
            .into_any(),
        Some(listed) => html::ul()
            .class("links joined")
            .child(
                listed
                    .into_iter()
                    .map(|guest| someone(guest, joined))
                    .collect::<Vec<_>>(),
            )
            .into_any(),
    }
}

/// One who joined, with what may be done about them.
fn someone(guest: JoinedGuest, joined: WhoJoined) -> impl IntoView {
    let day = |key: &'static str, at| {
        let mut told = FluentArgs::new();
        told.set("day", moment::human_day(at));
        speech::say_with(key, &told)
    };
    let name = guest
        .name
        .clone()
        .unwrap_or_else(|| speech::say("joined-former-account"));
    let mut through = FluentArgs::new();
    through.set("purpose", guest.through.named().to_owned());
    let reached = match guest.reached {
        Reached::WithAccount => "joined-with-account",
        Reached::ByEmail => "joined-by-email",
        Reached::NoWay => "joined-no-email",
    };
    let id = guest.guest.clone();
    let asked = Memo::new(move |_| joined.shutting_out.get().as_ref() == Some(&id));
    let (asking, shutting, letting) = (
        guest.guest.clone(),
        guest.guest.clone(),
        guest.guest.clone(),
    );
    let mut asked_about = FluentArgs::new();
    asked_about.set("name", name.clone());
    let question = speech::say_with("joined-shut-out-asked", &asked_about);
    let shut_out_at = guest.shut_out_at;

    html::li()
        .class("link")
        .class(("shut-out", guest.is_shut_out()))
        .child((
            html::div().class("what").child((
                html::b().child(name),
                html::div().class("facts").child((
                    html::span()
                        .class("chip")
                        .child(speech::say_with("joined-through", &through)),
                    html::span()
                        .class("chip")
                        .child(day("joined-on", guest.joined_at)),
                    html::span().class("chip").child(speech::say(reached)),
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
                            .on(ev::click, {
                                let letting = letting.clone();
                                move |_| joined.shut_out(letting.clone(), false)
                            })
                            .child(speech::said("joined-let-back-in")),
                    )
                    .into_any(),
                (false, false) => html::div()
                    .class("acts")
                    .child(
                        html::button()
                            .r#type("button")
                            .class("quiet")
                            .on(ev::click, {
                                let asking = asking.clone();
                                move |_| joined.shutting_out.set(Some(asking.clone()))
                            })
                            .child(speech::said("joined-shut-out")),
                    )
                    .into_any(),
                (false, true) => html::div()
                    .class("acts asked")
                    .child((
                        html::p().child(question.clone()),
                        html::button()
                            .r#type("button")
                            .on(ev::click, move |_| joined.shutting_out.set(None))
                            .child(speech::said("joined-keep")),
                        html::button()
                            .r#type("button")
                            .class("danger")
                            .on(ev::click, {
                                let shutting = shutting.clone();
                                move |_| joined.shut_out(shutting.clone(), true)
                            })
                            .child(speech::said("joined-shut-out-confirm")),
                    ))
                    .into_any(),
            },
        ))
}
