use leptos::prelude::*;
use leptos::{IntoView, component, ev, html};
use time::Duration;

use crate::accounts::{CurrentSession, PendingDeletion, SignInState, service};
use crate::shared::browser::moment;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::shell;
use crate::speech;

const KEPT_BEFORE_DELETION: Duration = Duration::days(30);

#[component]
pub fn DeletionPendingPage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let deletion = match untrack(|| session.state()) {
        SignInState::DeletionPending(account) => account.deletion,
        _ => None,
    };

    (
        shell::masthead(None),
        html::main()
            .class("signing-in deletion-pending")
            .child(deletion.map(|deletion| Deletion::of(session, deletion).view())),
    )
}

/// The deletion of the signed-in account, told while it is pending: who asked for it and when it happens.
/// A deletion the account asked for itself may be called off, which keeps the account.
#[derive(Clone, Copy)]
struct Deletion {
    session: CurrentSession,
    pending: PendingDeletion,
    refused: Refused,
    keeping: Act,
}

impl Deletion {
    fn of(session: CurrentSession, pending: PendingDeletion) -> Self {
        let refused = Refused::new();
        let keeping = Act::new(move |(), _: Here| {
            refused.clear();
            async move {
                match service::keep_account().await {
                    Ok(account) => session.signed_in(account),
                    Err(failed) => refused.tell(failed),
                }
            }
        });

        Self {
            session,
            pending,
            refused,
            keeping,
        }
    }

    fn view(self) -> impl IntoView {
        let by_the_operator = self.pending.by_the_operator;

        (
            html::h1().child(speech::said("deletion-pending-heading")),
            match by_the_operator {
                true => self.by_the_operator().into_any(),
                false => self.asked().into_any(),
            },
            html::button()
                .r#type("button")
                .class("turning")
                .on(ev::click, move |_| self.session.sign_out())
                .child(speech::said(if by_the_operator {
                    "deletion-pending-sign-out"
                } else {
                    "deletion-pending-let-go"
                })),
        )
    }

    fn by_the_operator(self) -> impl IntoView {
        let until = moment::human_day(self.pending.until);

        html::p().child(move || {
            speech::say_with(
                "deletion-pending-by-the-operator",
                &[("until", until.as_str().into())],
            )
        })
    }

    /// The deletion the account asked for, with the button that keeps the account.
    fn asked(self) -> impl IntoView {
        let until = moment::human_day(self.pending.until);
        let asked = moment::human_day(self.pending.until - KEPT_BEFORE_DELETION);

        (
            html::p().child(move || {
                speech::say_with(
                    "deletion-pending-asked",
                    &[
                        ("asked", asked.as_str().into()),
                        ("until", until.as_str().into()),
                    ],
                )
            }),
            html::p().child(speech::said("deletion-pending-nothing-lost")),
            self.refused.shown(),
            html::button()
                .r#type("button")
                .class("primary")
                .attr("aria-busy", move || self.keeping.busy_on(&()))
                .on(ev::click, move |_| self.keeping.start(()))
                .child(speech::said("deletion-pending-keep")),
        )
    }
}
