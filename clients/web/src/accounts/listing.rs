use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::deletion_dialog::DeletionDialog;
use crate::accounts::lock_dialog::LockDialog;
use crate::accounts::model::ListedAccount;
use crate::accounts::role_dialog::RoleDialog;
use crate::accounts::roster::Roster;
use crate::accounts::ways_in_dialog::WaysInDialog;
use crate::accounts::{CurrentSession, SignInState};
use crate::shared::browser::moment;
use crate::shared::components::avatar;
use crate::shared::components::blocks;
use crate::shared::components::blocks::{ListCard, Row};
use crate::shared::components::disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

pub fn accounts_listing() -> impl IntoView {
    Roster::asked().view(expect_context::<CurrentSession>())
}

/// Whether the account listed is the one signed in.
fn is_yourself(session: CurrentSession, account: &ListedAccount) -> bool {
    match session.state.get_untracked() {
        SignInState::SignedIn(signed_in) => signed_in.email == account.email,
        _ => false,
    }
}

impl Roster {
    /// What failed, the list of accounts with "Show more", and the dialog open for an account.
    fn view(self, session: CurrentSession) -> impl IntoView {
        (
            move || (!self.in_dialog()).then(|| self.refused.shown()),
            blocks::list_card(ListCard {
                style_class: "accounts",
                heading: speech::said("instance-accounts-heading"),
                tools: (),
                body: blocks::rows(move || {
                    self.shown()
                        .into_iter()
                        .map(|account| {
                            let yourself = crate::accounts::listing::is_yourself(session, &account);
                            listed(self, account, yourself)
                        })
                        .collect_view()
                }),
                foot: move || {
                    self.next().map(|next| {
                        blocks::more(
                            "instance-accounts-more",
                            move || self.loading(),
                            move |_| self.load(Some(next.clone())),
                        )
                    })
                },
            }),
            move || {
                self.seeing_ways_in
                    .get()
                    .map(|account| WaysInDialog::of(account, self).view())
            },
            move || {
                self.locking
                    .get()
                    .map(|account| LockDialog::for_account(account, self).view())
            },
            move || {
                self.deleting
                    .get()
                    .map(|account| DeletionDialog::for_account(account, self).view())
            },
            move || {
                self.changing_role.get().map(|account| {
                    let yourself = crate::accounts::listing::is_yourself(session, &account);
                    RoleDialog::for_account(account, self, yourself, session).view()
                })
            },
        )
    }
}

/// What an operator may choose in the menu of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Appoint,
    Dismiss,
    WaysIn,
    Unlock,
    Lock,
    Keep,
    Delete,
}

impl Choice {
    fn label(self) -> &'static str {
        match self {
            Self::Appoint => "instance-account-appoint",
            Self::Dismiss => "instance-account-dismiss",
            Self::WaysIn => "instance-account-ways-in",
            Self::Unlock => "instance-account-unlock",
            Self::Lock => "instance-account-lock",
            Self::Keep => "instance-account-keep",
            Self::Delete => "instance-account-delete",
        }
    }

    fn dangerous(self) -> bool {
        matches!(self, Self::Lock | Self::Delete)
    }

    fn chosen(self, roster: Roster, account: ListedAccount) {
        match self {
            Self::Appoint | Self::Dismiss => roster.open(roster.changing_role, account),
            Self::WaysIn => roster.open(roster.seeing_ways_in, account),
            Self::Unlock => roster.unlock(account.id),
            Self::Lock => roster.open(roster.locking, account),
            Self::Keep => roster.keep(account.id),
            Self::Delete => roster.open(roster.deleting, account),
        }
    }
}

/// Whether the account may be made an operator or no longer be one.
fn may_change_role(account: &ListedAccount) -> bool {
    account.deletion.is_none() && (account.operator || (account.verified && account.lock.is_none()))
}

/// Whether the account has a menu at all.
fn any_actions(account: &ListedAccount, yourself: bool) -> bool {
    may_change_role(account) || !account.operator || account.second_factor || !yourself
}

/// What the menu of an account offers, in its order.
fn choices(account: &ListedAccount, yourself: bool) -> Vec<Choice> {
    let leaving = account.deletion.is_some();
    let mut offered = Vec::new();
    if may_change_role(account) {
        offered.push(if account.operator {
            Choice::Dismiss
        } else {
            Choice::Appoint
        });
    }
    offered.push(Choice::WaysIn);
    if !account.operator && !leaving {
        offered.push(if account.lock.is_some() {
            Choice::Unlock
        } else {
            Choice::Lock
        });
    }
    if leaving {
        offered.push(Choice::Keep);
    } else if !yourself {
        offered.push(Choice::Delete);
    }

    offered
}

/// The actions an operator may take on an account, collected behind one button.
/// This keeps room in the row for the account's name and details.
fn actions(roster: Roster, account: ListedAccount, yourself: bool) -> impl IntoView {
    let anything = crate::accounts::listing::any_actions(&account, yourself);
    let labelled = speech::say_with(
        "instance-account-actions",
        &[("name", account.name.as_str().into())],
    );
    let account = StoredValue::new(account);
    let id = move || account.with_value(|account| account.id.clone());
    let open = Memo::new(move |_| roster.menu.is_open(&id()));
    let button: NodeRef<html::Button> = NodeRef::new();

    html::div()
        .class("actions")
        .on(ev::click, crate::shared::components::clicks::kept_inside)
        .on(
            ev::keydown,
            disclosure::closed_on_escape(
                move || open.get_untracked(),
                move || roster.menu.close(),
                button,
            ),
        )
        .child(anything.then(|| {
            (
                html::button()
                    .node_ref(button)
                    .r#type("button")
                    .class("menu-button")
                    .attr("aria-label", labelled.clone())
                    .attr("title", labelled)
                    .attr("aria-expanded", move || open.get().to_string())
                    .on(ev::click, move |_| roster.menu.toggle(&id()))
                    .child(icons::mark(Icon::More)),
                move || {
                    open.get().then(|| {
                        html::div()
                            .class("menu")
                            .on(ev::click, move |_| disclosure::focus_given_back(button))
                            .child(menu_items(roster, account, yourself))
                    })
                },
            )
        }))
}

fn menu_items(
    roster: Roster,
    account: StoredValue<ListedAccount>,
    yourself: bool,
) -> impl IntoView {
    account
        .with_value(|account| crate::accounts::listing::choices(account, yourself))
        .into_iter()
        .map(|choice| {
            html::button()
                .r#type("button")
                .class(("danger", choice.dangerous()))
                .on(ev::click, move |_| {
                    roster.menu.close();
                    choice.chosen(roster, account.get_value());
                })
                .child(speech::said(choice.label()))
        })
        .collect_view()
}

fn listed(roster: Roster, account: ListedAccount, yourself: bool) -> impl IntoView {
    let acting = actions(roster, account.clone(), yourself);
    let signed_up = speech::say_with(
        "instance-account-signed-up",
        &[("when", moment::human_time(account.signed_up_at).into())],
    );

    blocks::row(Row {
        leading: avatar::avatar(account.id.as_str(), Some(&account.name), None),
        name: account.name.clone(),
        detail: (
            html::span().class("email").child(account.email.clone()),
            html::span().class("between").child(" · "),
            html::span().class("signed-up").child(signed_up),
        ),
        marks: marks(account),
        actions: acting,
    })
}

/// The marks of an account: unverified, operator, second step, leaving, and locked with the reason.
fn marks(account: ListedAccount) -> impl IntoView {
    (
        (!account.verified).then(|| {
            html::span()
                .class("mark")
                .child(speech::said("instance-account-unverified"))
        }),
        account.operator.then(|| {
            html::span()
                .class("mark operator")
                .child(speech::said("instance-account-operator"))
        }),
        account.second_factor.then(|| {
            html::span()
                .class("mark")
                .child(speech::said("instance-account-two-step"))
        }),
        account.deletion.map(|deletion| {
            html::span().class("mark leaving").child(speech::say_with(
                "instance-account-leaving",
                &[("when", moment::human_day(deletion.until).into())],
            ))
        }),
        account.lock.map(|lock| {
            html::p().class("lock").child((
                html::span().class("mark locked").child(speech::say_with(
                    "instance-account-locked",
                    &[("when", moment::human_time(lock.since).into())],
                )),
                html::span().class("reason").child(lock.reason),
            ))
        }),
    )
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::accounts::model::{AccountId, OperatorLock, PendingDeletion};

    fn grace() -> ListedAccount {
        ListedAccount {
            id: AccountId::from("account_2".to_owned()),
            version: 3,
            name: "Grace Hopper".to_owned(),
            email: "grace@example.com".to_owned(),
            verified: true,
            operator: false,
            signed_up_at: datetime!(2026-10-23 08:00 UTC),
            lock: None,
            second_factor: false,
            deletion: None,
        }
    }

    fn leaving() -> Option<PendingDeletion> {
        Some(PendingDeletion {
            until: datetime!(2026-12-09 10:00 UTC),
            by_the_operator: true,
        })
    }

    #[test]
    fn another_account_may_be_appointed_locked_and_deleted() {
        // when: the menu of another verified account is offered
        let offered = choices(&grace(), false);

        // then: it may be appointed, seen, locked and deleted
        assert_eq!(
            offered,
            [
                Choice::Appoint,
                Choice::WaysIn,
                Choice::Lock,
                Choice::Delete
            ]
        );
    }

    #[test]
    fn an_operator_may_be_dismissed_but_neither_locked_nor_yourself_deleted() {
        // given: yourself as an operator
        let operator = ListedAccount {
            operator: true,
            ..grace()
        };

        // when: your own menu is offered
        let offered = choices(&operator, true);

        // then: you may be dismissed and your ways in seen, nothing more
        assert_eq!(offered, [Choice::Dismiss, Choice::WaysIn]);
    }

    #[test]
    fn a_locked_account_is_unlocked_and_not_appointed() {
        // given: an account locked by the operator
        let locked = ListedAccount {
            lock: Some(OperatorLock {
                reason: "Sent spam.".to_owned(),
                since: datetime!(2026-11-05 09:30 UTC),
            }),
            ..grace()
        };

        // expect: it may be unlocked, not appointed
        assert_eq!(
            choices(&locked, false),
            [Choice::WaysIn, Choice::Unlock, Choice::Delete]
        );
    }

    #[test]
    fn an_account_leaving_is_only_kept() {
        // given: an account marked to be deleted
        let marked = ListedAccount {
            deletion: leaving(),
            ..grace()
        };

        // expect: it may be kept, and neither appointed nor locked
        assert_eq!(choices(&marked, false), [Choice::WaysIn, Choice::Keep]);
    }

    #[test]
    fn your_own_account_as_an_operator_without_a_second_step_has_no_menu_when_leaving() {
        // given: yourself, an operator marked to be deleted, without a second step
        let you = ListedAccount {
            operator: true,
            deletion: leaving(),
            ..grace()
        };

        // expect: there is nothing to act on
        assert!(!any_actions(&you, true));
        // and: another account always has a menu
        assert!(any_actions(&you, false));
    }
}
