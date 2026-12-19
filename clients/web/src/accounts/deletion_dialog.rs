use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};
use time::{Duration, OffsetDateTime};

use crate::accounts::model::{AccountId, ListedAccount};
use crate::accounts::roster::{Intent, Roster};
use crate::shared::browser::moment;
use crate::shared::components::dialog;
use crate::speech;

const KEPT_BEFORE_DELETION: Duration = Duration::days(30);

/// Asks the operator to confirm before another account is marked for deletion.
/// The dialog says when the account will be deleted, and closes once the mark landed.
#[derive(Clone, Copy)]
pub(super) struct DeletionDialog {
    account: StoredValue<ListedAccount>,
    roster: Roster,
    until: OffsetDateTime,
}

impl DeletionDialog {
    pub(super) fn for_account(account: ListedAccount, roster: Roster) -> Self {
        Self {
            account: StoredValue::new(account),
            roster,
            until: moment::now() + KEPT_BEFORE_DELETION,
        }
    }

    fn id(self) -> AccountId {
        self.account.with_value(|account| account.id.clone())
    }

    fn name(self) -> String {
        self.account.with_value(|account| account.name.clone())
    }

    fn close(self) {
        self.roster.close(self.roster.deleting);
    }

    fn mark(self) {
        let marked = self
            .roster
            .intended(&self.id(), Intent::MarkForDeletion { until: self.until });
        task::spawn_local(async move {
            if marked.await {
                self.close();
            }
        });
    }

    pub(super) fn view(self) -> impl IntoView {
        let title = Signal::derive(move || {
            speech::say_with("instance-delete-dialog", &[("name", self.name().into())])
        });
        let told = speech::say_with(
            "instance-delete-hint",
            &[
                ("name", self.name().into()),
                ("until", moment::human_day(self.until).into()),
            ],
        );

        dialog::modal(
            title,
            "deleting-account",
            move || self.close(),
            (
                html::p().class("hint").child(told),
                self.refused(),
                dialog::actions(
                    move || self.close(),
                    html::button()
                        .r#type("button")
                        .class("danger")
                        .attr("aria-busy", move || {
                            self.roster.changing(&self.id()).then_some("true")
                        })
                        .on(ev::click, move |_| self.mark())
                        .child(speech::said("instance-delete-confirm")),
                ),
            ),
        )
    }

    /// What failed; a deletion refused until the projects are handed over says so in its own words.
    fn refused(self) -> impl IntoView {
        move || match self.roster.must_hand_over() {
            false => self.roster.refused.shown().into_any(),
            true => html::p()
                .class("problem")
                .role("alert")
                .child(speech::say_with(
                    "instance-delete-hand-over",
                    &[("name", self.name().into())],
                ))
                .into_any(),
        }
    }
}
