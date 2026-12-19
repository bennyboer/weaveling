use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};

use crate::accounts::CurrentSession;
use crate::accounts::listed::ListedAccount;
use crate::accounts::roster::{Intent, Roster};
use crate::dialog;
use crate::speech;

fn naming(key: &'static str, name: &str) -> String {
    let mut args = FluentArgs::new();
    args.set("name", name.to_owned());

    speech::say_with_args(key, &args)
}

/// The texts of the role dialog: its title, its hint, and the label of the button that changes the role.
/// Dismissing yourself warns that you lose the operator's pages.
fn words(dismissing: bool, yourself: bool) -> (&'static str, &'static str, &'static str) {
    match (dismissing, yourself) {
        (false, _) => (
            "instance-appoint-dialog",
            "instance-appoint-hint",
            "instance-appoint-confirm",
        ),
        (true, false) => (
            "instance-dismiss-dialog",
            "instance-dismiss-hint",
            "instance-dismiss-confirm",
        ),
        (true, true) => (
            "instance-dismiss-dialog",
            "instance-dismiss-yourself-hint",
            "instance-dismiss-confirm",
        ),
    }
}

/// Asks the operator to confirm before an account is made an operator or no longer is one.
/// It closes once the change landed; yourself dismissed, the session is asked for anew.
#[derive(Clone, Copy)]
pub(super) struct RoleDialog {
    account: StoredValue<ListedAccount>,
    roster: Roster,
    yourself: bool,
    session: CurrentSession,
}

impl RoleDialog {
    pub(super) fn for_account(
        account: ListedAccount,
        roster: Roster,
        yourself: bool,
        session: CurrentSession,
    ) -> Self {
        Self {
            account: StoredValue::new(account),
            roster,
            yourself,
            session,
        }
    }

    fn id(self) -> String {
        self.account.with_value(|account| account.id.clone())
    }

    fn dismissing(self) -> bool {
        self.account.with_value(|account| account.operator)
    }

    fn close(self) {
        self.roster.close(self.roster.changing_role);
    }

    fn change(self) {
        let intent = if self.dismissing() {
            Intent::Dismiss
        } else {
            Intent::Appoint
        };
        let landed = self.roster.intended(&self.id(), intent);
        task::spawn_local(async move {
            let landed = landed.await;
            if landed && self.yourself {
                self.session.ask_again();
            }
            if landed {
                self.close();
            }
        });
    }

    pub(super) fn view(self) -> impl IntoView {
        let dismissing = self.dismissing();
        let (title_key, hint_key, confirm_key) =
            crate::accounts::role_dialog::words(dismissing, self.yourself);
        let name = self.account.with_value(|account| account.name.clone());
        let hint = naming(hint_key, &name);
        let title = Signal::derive(move || naming(title_key, &name));

        dialog::modal(
            title,
            "change-role",
            move || self.close(),
            (
                html::p().class("hint").child(hint),
                self.roster.refused.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| self.close())
                        .child(speech::said("instance-role-cancel")),
                    html::button()
                        .r#type("button")
                        .class(if dismissing { "danger" } else { "primary" })
                        .attr("aria-busy", move || {
                            self.roster.changing(&self.id()).then_some("true")
                        })
                        .on(ev::click, move |_| self.change())
                        .child(speech::said(confirm_key)),
                )),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dismissing_yourself_is_warned_of_in_its_own_words() {
        // expect: appointing reads the same for anyone
        assert_eq!(words(false, true), words(false, false));
        // and: dismissing yourself has its own hint under the same title and button
        let (title, hint, confirm) = words(true, true);
        assert_eq!(hint, "instance-dismiss-yourself-hint");
        assert_eq!((title, confirm), {
            let (title, _, confirm) = words(true, false);
            (title, confirm)
        });
    }
}
