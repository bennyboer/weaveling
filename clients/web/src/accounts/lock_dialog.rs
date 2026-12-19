use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};

use crate::accounts::model::{AccountId, ListedAccount};
use crate::accounts::roster::{Intent, Roster};
use crate::shared::browser::moment;
use crate::shared::components::dialog;
use crate::speech;

/// Asks the operator for the reason before an account is locked; it closes once the lock landed.
#[derive(Clone, Copy)]
pub(super) struct LockDialog {
    account: StoredValue<ListedAccount>,
    roster: Roster,
    reason: RwSignal<String>,
}

impl LockDialog {
    pub(super) fn for_account(account: ListedAccount, roster: Roster) -> Self {
        Self {
            account: StoredValue::new(account),
            roster,
            reason: RwSignal::new(String::new()),
        }
    }

    fn id(self) -> AccountId {
        self.account.with_value(|account| account.id.clone())
    }

    fn close(self) {
        self.roster.close(self.roster.locking);
    }

    fn lock(self) {
        let locked = self.roster.intended(
            &self.id(),
            Intent::Lock {
                typed: self.reason.get_untracked(),
                since: moment::now(),
            },
        );
        task::spawn_local(async move {
            if locked.await {
                self.close();
            }
        });
    }

    pub(super) fn view(self) -> impl IntoView {
        let name = self.account.with_value(|account| account.name.clone());
        let hint = speech::say_with("instance-lock-hint", &[("name", name.as_str().into())]);
        let title = Signal::derive(move || {
            speech::say_with("instance-lock-dialog", &[("name", name.as_str().into())])
        });

        dialog::modal(
            title,
            "lock-account",
            move || self.close(),
            (
                html::p().class("hint").child(hint),
                html::form()
                    .on(ev::submit, move |event| {
                        event.prevent_default();
                        self.lock();
                    })
                    .child((
                        self.reason_field(),
                        self.roster.refused.shown(),
                        self.actions(),
                    )),
            ),
        )
    }

    fn reason_field(self) -> impl IntoView {
        let reason = self.reason;

        html::label().class("field").child((
            html::span().child(speech::said("instance-lock-reason")),
            html::textarea()
                .required(true)
                .prop("value", move || reason.get())
                .on(ev::input, move |event| {
                    reason.set(event_target_value(&event))
                }),
        ))
    }

    fn actions(self) -> impl IntoView {
        dialog::actions(
            move || self.close(),
            html::button()
                .r#type("submit")
                .class("danger")
                .attr("aria-busy", move || {
                    self.roster.changing(&self.id()).then_some("true")
                })
                .child(speech::said("instance-lock-confirm")),
        )
    }
}
