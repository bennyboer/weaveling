/// Asking for the account's own deletion, and the projects to hand over first.
mod deletion;

use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, component, ev, html, view};
use leptos_router::components::A;

use crate::accounts::profile_card::ProfileCard;
use crate::accounts::your_account::deletion::{DeletionAsked, ToHandOver};
use crate::accounts::{CurrentSession, SecondFactorInUse, SignInState, SignedInAccount};
use crate::assets::service as assets;
use crate::assets::storage_page;
use crate::shared::browser::route;
use crate::shared::components::blocks;
use crate::shared::components::blocks::PageFrame;
use crate::shell;
use crate::speech;
use crate::speech::Speech;

/// What the account deletion shows.
/// It shows nothing yet, the confirmation question, or the projects that must be handed over first.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Deleting {
    Not,
    Asking,
    HandingOver(Vec<ToHandOver>),
}

#[component]
pub fn YourAccountPage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();

    (
        shell::masthead(None),
        blocks::page(PageFrame {
            style_class: "your-account",
            heading: speech::said("your-account-heading"),
            lead: None,
            tabs: (),
            content: move || match session.state.get() {
                SignInState::SignedIn(account) => Some(YourAccount::of(session, account).view()),
                _ => None,
            },
        }),
    )
}

/// The account's own page: its cards, and its deletion, asked for in a dialog.
#[derive(Clone, Copy)]
struct YourAccount {
    session: CurrentSession,
    account: StoredValue<SignedInAccount>,
    deleting: RwSignal<Deleting>,
}

impl YourAccount {
    fn of(session: CurrentSession, account: SignedInAccount) -> Self {
        Self {
            session,
            account: StoredValue::new(account),
            deleting: RwSignal::new(Deleting::Not),
        }
    }

    fn stop_deleting(self) {
        self.deleting.set(Deleting::Not);
    }

    fn view(self) -> impl IntoView {
        let (account, factor) = self
            .account
            .with_value(|account| (account.clone(), account.second_factor));
        let session = self.session;
        let security_offered = session.totp_offered() || session.keys_offered() || factor.is_some();
        let close = move || self.stop_deleting();

        (
            blocks::cards((
                ProfileCard::of(session, account).view(),
                security_offered.then(|| security_card(factor)),
                notifications_card(),
                storage_card(),
            )),
            blocks::irreversible(
                "deleting",
                speech::said("your-account-delete-heading"),
                speech::said("your-account-delete-hint"),
                html::button()
                    .r#type("button")
                    .class("danger")
                    .on(ev::click, move |_| self.deleting.set(Deleting::Asking))
                    .child(speech::said("your-account-delete")),
            ),
            move || match self.deleting.get() {
                Deleting::Not => None,
                Deleting::Asking => Some(DeletionAsked::of(self).view().into_any()),
                Deleting::HandingOver(projects) => {
                    Some(deletion::handing_over(projects, close).into_any())
                }
            },
        )
    }
}

/// The card that says how the account signs in, and leads to its security page.
fn security_card(factor: Option<SecondFactorInUse>) -> impl IntoView {
    let on = factor.is_some();
    let details = move || {
        let factor = factor.as_ref()?;
        let mut ways = Vec::new();
        if factor.answered_by_totp {
            ways.push(speech::say("security-app"));
        }
        if factor.answered_by_key {
            ways.push(speech::say("another-way-key"));
        }
        ways.push(speech::say_with(
            "your-account-codes-left",
            &[("left", factor.recovery_codes_left.into())],
        ));

        Some(ways.join(" · "))
    };

    blocks::card(
        "security",
        (
            html::h2().child(speech::said("security-heading")),
            html::p().class("status").child(if on {
                speech::said("your-account-security-on")
            } else {
                speech::said("your-account-security-off")
            }),
            move || details().map(|details| html::p().class("hint").child(details)),
            view! { <A href=route::SECURITY>{speech::said("your-account-security-manage")}</A> },
        ),
    )
}

/// The card that leads to choosing how one hears of each kind of notice.
fn notifications_card() -> impl IntoView {
    blocks::card(
        "notifications",
        (
            html::h2().child(speech::said("notifications")),
            html::p()
                .class("hint")
                .child(speech::said("your-account-notifications-hint")),
            view! {
                <A href=route::NOTIFICATION_SETTINGS>
                    {speech::said("your-account-notifications-link")}
                </A>
            },
        ),
    )
}

/// The card that says how much storage the account's media use, and leads to them.
fn storage_card() -> impl IntoView {
    let speech = expect_context::<Speech>();
    let usage = RwSignal::new(None);
    task::spawn_local(async move {
        if let Ok(told) = assets::usage().await {
            usage.set(Some(told));
        }
    });

    blocks::card(
        "storage",
        (
            html::h2().child(speech::said("storage-heading")),
            move || usage.get().map(|usage| storage_page::used(usage, speech)),
            view! { <A href=route::STORAGE>{speech::said("your-account-storage-link")}</A> },
        ),
    )
}
