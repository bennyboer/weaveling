use std::future::Future;
use std::mem;

use accounts_contract::refused;
use leptos::ev;
use leptos::prelude::*;
use time::OffsetDateTime;

use crate::accounts::model::{AccountId, KeyId, ListedAccount, OperatorLock, PendingDeletion};
use crate::accounts::service;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::paged::Paged;
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy;
use crate::shared::networking::working_copy::{Versioned, WorkingCopies};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Intent {
    Lock {
        typed: String,
        since: OffsetDateTime,
    },
    Unlock,
    Appoint,
    Dismiss,
    TurnOffSecondFactor,
    RemoveKey(KeyId),
    MarkForDeletion {
        until: OffsetDateTime,
    },
    Keep,
}

/// The accounts on the instance as the operator sees them, read a page at a time and changed through
/// their working copies; what failed last, the menu open, and the dialog asked for an account.
#[derive(Clone, Copy)]
pub(super) struct Roster {
    accounts: WorkingCopies<AccountId, ListedAccount, Intent>,
    pages: Paged<ListedAccount>,
    pub(super) refused: Refused,
    /// Whether what failed last was a deletion refused until the account's projects are handed over.
    pub(super) locking: RwSignal<Option<ListedAccount>>,
    pub(super) changing_role: RwSignal<Option<ListedAccount>>,
    pub(super) seeing_ways_in: RwSignal<Option<ListedAccount>>,
    pub(super) deleting: RwSignal<Option<ListedAccount>>,
    menu: RwSignal<Option<AccountId>>,
}

impl Roster {
    pub(super) fn asked() -> Self {
        let refused = Refused::new();
        let accounts = WorkingCopies::new(
            move |id: AccountId, on: ListedAccount, intent: Intent| async move {
                match &intent {
                    Intent::Lock { typed, .. } => {
                        service::lock_account(&id, typed, on.version).await?
                    }
                    Intent::Unlock => service::unlock_account(&id, on.version).await?,
                    Intent::Appoint => service::appoint_operator(&id, on.version).await?,
                    Intent::Dismiss => service::dismiss_operator(&id, on.version).await?,
                    Intent::TurnOffSecondFactor => service::remove_totp(&id, on.version).await?,
                    Intent::RemoveKey(key) => service::remove_key_of(&id, key, on.version).await?,
                    Intent::MarkForDeletion { .. } => {
                        service::mark_for_deletion(&id, on.version).await?
                    }
                    Intent::Keep => service::keep_account_of(&id, on.version).await?,
                }

                Ok(answered(
                    on,
                    &intent,
                    service::listed_account(&id).await.ok(),
                ))
            },
            move |id: AccountId| async move { service::listed_account(&id).await },
            move |failure| refused.tell(failure),
        );
        let roster = Self {
            accounts,
            pages: Paged::new(),
            refused,
            locking: RwSignal::new(None),
            changing_role: RwSignal::new(None),
            seeing_ways_in: RwSignal::new(None),
            deleting: RwSignal::new(None),
            menu: RwSignal::new(None),
        };
        roster.take_in_each_page();
        roster.close_the_menu_when_away();
        roster.load(None);

        roster
    }

    /// Takes the accounts of every page read into their working copies; a copy holding a newer
    /// version keeps it.
    fn take_in_each_page(self) {
        Effect::new(move |_| {
            let listed: Vec<(AccountId, ListedAccount)> = self.pages.listed.with(|listed| {
                listed
                    .iter()
                    .map(|account| (account.id.clone(), account.clone()))
                    .collect()
            });
            if listed.is_empty() {
                return;
            }
            untrack(|| self.accounts.take_in_all(listed));
        });
    }

    fn close_the_menu_when_away(self) {
        let clicking_away = window_event_listener(ev::click, move |_| self.close_menu());
        let escaping = window_event_listener(ev::keydown, move |event| {
            if event.key() == "Escape" {
                self.close_menu();
            }
        });
        on_cleanup(move || {
            clicking_away.remove();
            escaping.remove();
        });
    }

    /// Reads the first page, or the page after the cursor, adding it to those read.
    pub(super) fn load(self, after: Option<String>) {
        self.pages.load(
            after,
            move |failed| self.refuse(failed),
            |after| async move { service::list_accounts(after.as_deref()).await },
        );
    }

    /// The cursor of the next page, if there is one.
    pub(super) fn next(self) -> Option<String> {
        self.pages.next.get()
    }

    pub(super) fn loading(self) -> bool {
        self.pages.loading.get()
    }

    pub(super) fn shown(self) -> Vec<ListedAccount> {
        self.accounts.shown()
    }

    /// Tells what failed, above the list or in the dialog open.
    pub(super) fn refuse(self, failure: ApiError) {
        self.refused.tell(failure);
    }

    /// Forgets what failed.
    pub(super) fn forget_refused(self) {
        self.refused.clear();
    }

    /// Whether the deletion was refused until the account's projects are handed over.
    pub(super) fn must_hand_over(self) -> bool {
        self.refused.is(refused::PROJECTS_TO_HAND_OVER)
    }

    /// Opens a dialog for the account, which `dialog` holds while it is open.
    pub(super) fn open(self, dialog: RwSignal<Option<ListedAccount>>, account: ListedAccount) {
        dialog.set(Some(account));
    }

    /// Closes the dialog `dialog` holds, and forgets what failed in it.
    pub(super) fn close(self, dialog: RwSignal<Option<ListedAccount>>) {
        self.forget_refused();
        dialog.set(None);
    }

    /// Whether a dialog shows what failed, in place of the list.
    pub(super) fn in_dialog(self) -> bool {
        self.locking.with(Option::is_some)
            || self.changing_role.with(Option::is_some)
            || self.deleting.with(Option::is_some)
    }

    pub(super) fn menu_open_on(self, id: &AccountId) -> bool {
        self.menu.with(|menu| menu.as_ref() == Some(id))
    }

    /// Opens the menu of the account, or closes it where it was open.
    pub(super) fn toggle_menu(self, id: &AccountId) {
        self.menu
            .update(|menu| *menu = (menu.as_ref() != Some(id)).then(|| id.clone()));
    }

    pub(super) fn close_menu(self) {
        self.menu.set(None);
    }

    pub(super) fn intended(
        self,
        id: &AccountId,
        intent: Intent,
    ) -> impl Future<Output = bool> + use<> {
        let landing = (!untrack(|| self.accounts.unanswered_on(id))).then(|| {
            self.forget_refused();
            self.accounts.intended(id, intent)
        });

        async move {
            let Some(landing) = landing else {
                return false;
            };
            landing
                .await
                .map_err(|failure| self.refuse(failure))
                .is_ok()
        }
    }

    pub(super) fn changing(self, id: &AccountId) -> bool {
        self.accounts.unanswered_on(id)
    }

    pub(super) fn unlock(self, id: AccountId) {
        self.forget_refused();
        self.accounts.intend(&id, Intent::Unlock);
    }

    pub(super) fn keep(self, id: AccountId) {
        self.forget_refused();
        self.accounts.intend(&id, Intent::Keep);
    }
}

impl Versioned for ListedAccount {
    fn version(&self) -> u64 {
        self.version
    }
}

impl working_copy::Intent<ListedAccount> for Intent {
    fn lay_over(&self, account: &mut ListedAccount) {
        match self {
            Self::Lock { typed, since } => {
                account.lock = Some(OperatorLock {
                    reason: typed.trim().to_owned(),
                    since: *since,
                })
            }
            Self::Unlock => account.lock = None,
            Self::Appoint => account.operator = true,
            Self::Dismiss => account.operator = false,
            Self::TurnOffSecondFactor | Self::RemoveKey(_) => {}
            Self::MarkForDeletion { until } => {
                account.operator = false;
                account.deletion = Some(PendingDeletion {
                    until: *until,
                    by_the_operator: true,
                });
            }
            Self::Keep => account.deletion = None,
        }
    }

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        match (self, earlier) {
            (Self::RemoveKey(key), Self::RemoveKey(before)) => {
                (key == before).then(|| self.clone())
            }
            _ => (mem::discriminant(self) == mem::discriminant(earlier)).then(|| self.clone()),
        }
    }
}

fn answered(on: ListedAccount, intent: &Intent, read: Option<ListedAccount>) -> ListedAccount {
    if let Some(read) = read
        && read.version > on.version
    {
        return read;
    }

    let mut answered = on;
    working_copy::Intent::lay_over(intent, &mut answered);
    answered.version += 1;

    answered
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::shared::networking::working_copy::Intent as _;

    fn grace(operator: bool, lock: Option<OperatorLock>) -> ListedAccount {
        ListedAccount {
            id: AccountId::from("account_2".to_owned()),
            version: 3,
            name: "Grace Hopper".to_owned(),
            email: "grace@example.com".to_owned(),
            verified: true,
            operator,
            signed_up_at: datetime!(2026-10-23 08:00 UTC),
            lock,
            second_factor: true,
            deletion: None,
        }
    }

    fn a_lock_for(typed: &str) -> Intent {
        Intent::Lock {
            typed: typed.to_owned(),
            since: datetime!(2026-11-05 09:30 UTC),
        }
    }

    fn spam() -> OperatorLock {
        OperatorLock {
            reason: "Sent spam.".to_owned(),
            since: datetime!(2026-11-05 09:30 UTC),
        }
    }

    fn shown(mut on: ListedAccount, intent: &Intent) -> ListedAccount {
        intent.lay_over(&mut on);
        on
    }

    #[test]
    fn a_lock_on_its_way_shows_the_account_locked_for_the_reason_trimmed() {
        // when: a lock is laid over an account not locked
        let locked = shown(grace(false, None), &a_lock_for("  Sent spam. "));

        // then: it shows locked since then, for the reason without its spaces
        assert_eq!(locked.lock, Some(spam()));
    }

    #[test]
    fn an_unlock_on_its_way_shows_the_account_unlocked() {
        // expect: an unlock laid over a locked account shows it unlocked
        assert_eq!(
            shown(grace(false, Some(spam())), &Intent::Unlock).lock,
            None
        );
    }

    #[test]
    fn a_role_given_or_taken_shows_at_once() {
        // expect: appointing shows an operator
        assert!(shown(grace(false, None), &Intent::Appoint).operator);
        // and: dismissing shows one no longer
        assert!(!shown(grace(true, None), &Intent::Dismiss).operator);
    }

    #[test]
    fn a_way_in_removed_leaves_the_second_step_shown_until_the_account_is_read_again() {
        // given: an account with a second step
        let stepping = ListedAccount {
            second_factor: true,
            ..grace(false, None)
        };

        // expect: turning the app off or removing a key, another way may still answer it
        assert!(shown(stepping.clone(), &Intent::TurnOffSecondFactor).second_factor);
        assert!(
            shown(
                stepping,
                &Intent::RemoveKey(KeyId::from("key_blue".to_owned()))
            )
            .second_factor
        );
    }

    #[test]
    fn an_account_marked_shows_to_be_deleted_as_the_operator_asked_and_no_operator_and_kept_shows_neither()
     {
        // when: an operator is marked to be deleted
        let until = datetime!(2026-12-09 10:00 UTC);
        let marked = shown(grace(true, None), &Intent::MarkForDeletion { until });

        // then: it shows to be deleted on its day, asked by the operator, and no operator any more
        assert_eq!(
            marked.deletion,
            Some(PendingDeletion {
                until,
                by_the_operator: true,
            })
        );
        assert!(!marked.operator);
        // and: kept, it shows no deletion
        assert_eq!(shown(marked, &Intent::Keep).deletion, None);
    }

    #[test]
    fn only_the_same_change_waiting_is_merged_and_the_newer_one_wins() {
        // expect: a lock waiting after a lock is sent as the newer
        assert_eq!(
            a_lock_for("Second.").merged_after(&a_lock_for("First.")),
            Some(a_lock_for("Second."))
        );
        // and: a change of another kind waits its own turn
        assert_eq!(Intent::Unlock.merged_after(&a_lock_for("First.")), None);
        assert_eq!(Intent::Dismiss.merged_after(&Intent::Appoint), None);
        // and: removing one key never stands in for removing another
        let blue = Intent::RemoveKey(KeyId::from("key_blue".to_owned()));
        assert_eq!(
            Intent::RemoveKey(KeyId::from("key_green".to_owned())).merged_after(&blue),
            None
        );
        assert_eq!(blue.merged_after(&blue), Some(blue.clone()));
    }

    #[test]
    fn a_change_landed_stands_as_read_again_when_that_is_newer() {
        // given: the account as read again after appointing it, at a newer version
        let mut read = grace(true, None);
        read.version = 4;

        // expect: the answer is what was read
        assert_eq!(
            answered(grace(false, None), &Intent::Appoint, Some(read.clone())),
            read
        );
    }

    #[test]
    fn a_change_landed_but_not_read_newer_stands_one_version_on_with_the_change_in_it() {
        // given: an account at version three, read again no newer or not at all
        for read in [Some(grace(false, None)), None] {
            // when: appointing it is answered
            let answer = answered(grace(false, None), &Intent::Appoint, read);

            // then: it is an operator, one version on
            assert!(answer.operator);
            assert_eq!(
                answer.version, 4,
                "an answer no newer than what it was sent on would be ignored and the change would seem undone"
            );
        }
    }
}
