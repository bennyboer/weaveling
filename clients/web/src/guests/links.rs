use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::copy_button::copy_button;
use crate::dialog;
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

/// A copy's links as the dialog holds them: listed once asked for, the rest unfolded or not,
/// a new one being made, which one is asked about before it is withdrawn, and what last failed.
#[derive(Clone, Copy)]
struct Links {
    copy: StoredValue<ReadingCopyId>,
    listed: RwSignal<Option<Vec<GuestInvitation>>>,
    showing_all: RwSignal<bool>,
    making: RwSignal<bool>,
    withdrawing: RwSignal<Option<String>>,
    failed: RwSignal<Option<ApiError>>,
}

impl Links {
    fn of(copy: ReadingCopyId) -> Self {
        let links = Self {
            copy: StoredValue::new(copy),
            listed: RwSignal::new(None),
            showing_all: RwSignal::new(false),
            making: RwSignal::new(false),
            withdrawing: RwSignal::new(None),
            failed: RwSignal::new(None),
        };
        links.asked();

        links
    }

    fn asked(self) {
        let copy = self.copy.get_value();
        task::spawn_local(async move {
            match service::invitations_to(&copy).await {
                Ok(listed) => _ = self.listed.try_set(Some(listed)),
                Err(failure) => _ = self.failed.try_set(Some(failure)),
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
        let withdrawn = all.iter().filter(|link| !link.stands()).count();

        (all.len() > self.shown().len()).then_some((all.len(), withdrawn))
    }

    /// Puts a link just made on top of the list held here, as the server's list catches up only a moment later.
    fn made(self, link: GuestInvitation) {
        self.listed
            .update(|listed| listed.get_or_insert_with(Vec::new).insert(0, link));
        self.making.set(false);
    }

    /// Withdraws a link, and marks it so in the list held here, as the server's list catches up only a moment later.
    fn withdraw(self, link: String) {
        self.failed.set(None);
        task::spawn_local(async move {
            match service::withdraw(&link).await {
                Ok(()) => {
                    _ = self.withdrawing.try_set(None);
                    _ = self.listed.try_update(|listed| {
                        if let Some(withdrawn) =
                            listed.iter_mut().flatten().find(|held| held.id == link)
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
    let links = Links::of(copy);
    let tab = RwSignal::new(Tab::Links);
    let title = Signal::derive(move || match links.making.get() {
        true => speech::say("links-new-title"),
        false => {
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
            move || links.failed.get().map(problem::problem),
            move || joined.failed.get().map(problem::problem),
            move || match (links.making.get(), tab.get()) {
                (true, _) => new_link(links).into_any(),
                (false, Tab::Links) => (tabs(tab, links, joined), listed(links, close)).into_any(),
                (false, Tab::WhoJoined) => (
                    tabs(tab, links, joined),
                    who_joined::who_joined(joined),
                    closing(close),
                )
                    .into_any(),
            },
        ),
    )
}

/// The dialog's two lists, each with how many it holds once that is known.
fn tabs(tab: RwSignal<Tab>, links: Links, joined: WhoJoined) -> impl IntoView {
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

    html::div().class("links-tabs").role("tablist").child((
        choice(
            Tab::Links,
            "links-tab",
            Signal::derive(move || links.listed.with(|listed| listed.as_ref().map(Vec::len))),
        ),
        choice(
            Tab::WhoJoined,
            "joined-tab",
            Signal::derive(move || joined.count()),
        ),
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

fn listed(links: Links, close: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    (
        html::div().class("links-head").child((
            html::p()
                .class("links-intro")
                .child(speech::said("links-intro")),
            html::button()
                .r#type("button")
                .class("primary")
                .on(ev::click, move |_| links.making.set(true))
                .child((icons::mark(Icon::Plus), speech::said("links-new"))),
        )),
        move || {
            let shown = links.shown();
            match links.listed.with(Option::is_some) && shown.is_empty() {
                true => html::p()
                    .class("nothing-yet")
                    .child(speech::said("links-none"))
                    .into_any(),
                false => html::ul()
                    .class("links")
                    .child(
                        shown
                            .into_iter()
                            .map(|link| a_link(link, links))
                            .collect::<Vec<_>>(),
                    )
                    .into_any(),
            }
        },
        move || {
            links.folded().map(|(count, withdrawn)| {
                let mut told = FluentArgs::new();
                told.set("count", count);
                told.set("withdrawn", withdrawn);

                html::button()
                    .r#type("button")
                    .class("links-more")
                    .attr("aria-expanded", "false")
                    .on(ev::click, move |_| links.showing_all.set(true))
                    .child(speech::say_with("links-show-all", &told))
            })
        },
        closing(close),
    )
}

/// One link: what it is for, how many joined, whether it asks a password and when it was made;
/// while it works, its address copied and its withdrawal, asked about first.
fn a_link(link: GuestInvitation, links: Links) -> impl IntoView {
    let joined = {
        let mut told = FluentArgs::new();
        told.set("joined", link.joined);
        match link.at_most {
            Some(at_most) => {
                told.set("at_most", at_most);
                speech::say_with("links-joined-of", &told)
            }
            None => speech::say_with("links-joined", &told),
        }
    };
    let day = |key: &'static str, at| {
        let mut told = FluentArgs::new();
        told.set("day", moment::human_day(at));
        speech::say_with(key, &told)
    };
    let address = link.token.as_ref().map(|token| {
        format!(
            "{}{}",
            window().location().origin().unwrap_or_default(),
            route::shared_link(token)
        )
    });
    let id = link.id.clone();
    let asked = Memo::new(move |_| links.withdrawing.get().as_ref() == Some(&id));
    let (asking, withdrawing) = (link.id.clone(), link.id.clone());

    html::li()
        .class("link")
        .class(("withdrawn", !link.stands()))
        .child((
            html::div().class("what").child((
                html::b().child(link.purpose.clone()),
                html::div().class("facts").child((
                    html::span()
                        .class("chip")
                        .class(("full", link.is_full()))
                        .child(joined),
                    link.asks_password.then(|| {
                        html::span()
                            .class("chip")
                            .child(speech::said("links-password"))
                    }),
                    match link.withdrawn_at {
                        Some(at) => html::span()
                            .class("chip gone")
                            .child(day("links-withdrawn-on", at)),
                        None => html::span()
                            .class("chip")
                            .child(day("links-made", link.issued_at)),
                    },
                )),
            )),
            address.map(|address| {
                move || match asked.get() {
                    false => html::div()
                        .class("acts")
                        .child((
                            copy_button("links-copy", address.clone()),
                            html::button()
                                .r#type("button")
                                .class("quiet")
                                .on(ev::click, {
                                    let asking = asking.clone();
                                    move |_| links.withdrawing.set(Some(asking.clone()))
                                })
                                .child(speech::said("links-withdraw")),
                        ))
                        .into_any(),
                    true => html::div()
                        .class("acts asked")
                        .child((
                            html::p().child(speech::said("links-withdraw-asked")),
                            html::button()
                                .r#type("button")
                                .on(ev::click, move |_| links.withdrawing.set(None))
                                .child(speech::said("links-keep")),
                            html::button()
                                .r#type("button")
                                .class("danger")
                                .on(ev::click, {
                                    let withdrawing = withdrawing.clone();
                                    move |_| links.withdraw(withdrawing.clone())
                                })
                                .child(speech::said("links-withdraw-confirm")),
                        ))
                        .into_any(),
                }
            }),
        ))
}

/// A new link: what it is for, how many may join through it, and the password it asks, if any.
fn new_link(links: Links) -> impl IntoView {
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
        let copy = links.copy.get_value();
        let purpose = purpose.get_untracked();
        let at_most = limit().flatten();
        let password = asking_password
            .get_untracked()
            .then(|| password.get_untracked());

        async move {
            match service::issue_invitation(&copy, purpose.trim(), at_most, password).await {
                Ok(made) => links.made(made),
                Err(failure) => links.failed.set(Some(failure)),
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
                .on(ev::click, move |_| links.making.set(false))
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
