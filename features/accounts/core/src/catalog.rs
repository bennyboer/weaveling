use std::collections::BTreeMap;
use std::error::Error;

use async_trait::async_trait;
use eventsourcing::Version;
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::account::Account;
use crate::deletion::PendingDeletion;
use crate::id::AccountId;
use crate::lock::{Lock, LockKind};
use crate::name::AccountName;
use email::EmailAddress;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSummary {
    pub id: AccountId,
    pub version: Version,
    pub name: AccountName,
    pub email: EmailAddress,
    pub verified: bool,
    pub operator: bool,
    pub signed_up_at: OffsetDateTime,
    pub locks: BTreeMap<LockKind, Lock>,
    pub second_factor: bool,
    pub deletion: Option<PendingDeletion>,
}

/// What an account is in a project, as the project's members last reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InProject {
    Owner,
    Member,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of accounts could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: in `account_summaries`, each account's name, email address and locks.
/// In `project_holdings`, what each account is in each project.
/// `disbanded_projects` and `trashed_projects` keep no personal data.
/// Kept so that operators can list accounts, and to know who must hand over a project.
/// Cleaned up: `catalogue-account` forgets an account's summary and holdings once it is deleted.
/// `forget-old-account-tombstones` forgets removed holdings and disbanded projects after a while.
/// `forget-old-account-tombstones` also forgets the trash state of projects deleted a while ago.
#[async_trait]
pub trait AccountCatalog: Send + Sync {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &AccountSummary,
    ) -> Result<(), CatalogError>;

    async fn listed_after(
        &self,
        after: Option<&AccountId>,
        at_most: usize,
    ) -> Result<Vec<AccountSummary>, CatalogError>;

    /// Forgets a deleted account completely: its entry in the list and what it was in any project.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError>;

    /// Remembers what an account is in a project, as of a given time and version of the members.
    /// `held` is none if the account is no longer in the project.
    /// The version makes sure that an older message arriving late changes nothing.
    /// For example, a join that arrives after the removal that followed it is ignored.
    async fn remember_holding(
        &self,
        transaction: &mut Transaction,
        project: &str,
        account: &AccountId,
        version: Version,
        held: Option<InProject>,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Remembers that a project's members were disbanded because the project was deleted, as of a given time.
    /// After that, nobody is anything in the project anymore.
    async fn remember_disbanded(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets the projects disbanded before the given time, with everything held in them.
    /// Also forgets the members removed before that time.
    /// It forgets at most `at_most` of each.
    /// These records only guard against late messages.
    /// Once no message about them can be retried anymore, they are no longer needed.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// Remembers whether a project is in the trash, at a version of the project.
    /// The version makes sure that an older message arriving late changes nothing.
    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), CatalogError>;

    /// Remembers that a project was deleted at a version, as of a given time.
    /// The project is then out of the trash, and an older trashing arriving late changes nothing.
    /// The tombstone is forgotten with the others by `forget_tombstones_laid_before`.
    async fn forget_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Whether the project is in the trash, read in the transaction given.
    async fn is_in_the_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
    ) -> Result<bool, CatalogError>;

    /// The projects that the account is the last owner of, and that others are in.
    /// Projects in the trash are left out.
    /// They are ordered by project.
    async fn projects_to_hand_over(&self, account: &AccountId)
    -> Result<Vec<String>, CatalogError>;

    /// Whether two accounts are both in at least one project, neither disbanded nor in the trash.
    async fn share_a_project(
        &self,
        one: &AccountId,
        other: &AccountId,
    ) -> Result<bool, CatalogError>;
}

impl AccountSummary {
    pub fn of(id: AccountId, version: Version, account: &Account) -> Self {
        Self {
            id,
            version,
            name: account.name().clone(),
            email: account.email().clone(),
            verified: account.is_verified(),
            operator: account.is_operator(),
            signed_up_at: account.signed_up_at(),
            locks: account.locks().clone(),
            second_factor: account.second_factor().is_some(),
            deletion: account.pending_deletion(),
        }
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{Agent, Aggregate, AggregateContext, AggregateId, EventMetadata};

    use super::*;
    use crate::account::{AccountEvent, KIND};
    use crate::lock::LockReason;

    fn stamped(version: u64, seconds: i64) -> EventMetadata {
        EventMetadata {
            aggregate: AggregateId::from("account_1"),
            kind: KIND,
            version: Version::of(version),
            agent: Agent::System,
            occurred_at: clock::at(seconds),
            is_snapshot: false,
            context: AggregateContext::default(),
        }
    }

    #[test]
    fn a_summary_tells_what_the_account_is_at_its_version() {
        // given: a locked operator not yet verified
        let email = EmailAddress::new("ada@example.com").expect("a plain address");
        let name = AccountName::new("Ada").expect("a plain name");
        let mut account = Account::from_first(
            &AccountEvent::SignedUp {
                email: email.clone(),
                name: name.clone(),
            },
            &stamped(1, 1_000),
        )
        .expect("signing up gives birth");
        account.apply(&AccountEvent::BecameOperator, &stamped(2, 2_000));
        let reason = LockReason::new("Sent spam.").expect("a plain reason");
        account.apply(
            &AccountEvent::Locked {
                kind: LockKind::Operator,
                reason: reason.clone(),
            },
            &stamped(3, 3_000),
        );
        let id = AccountId::generate(clock::at(1_000));

        // expect: its summary tells all of that
        assert_eq!(
            AccountSummary::of(id, Version::of(3), &account),
            AccountSummary {
                id,
                version: Version::of(3),
                name,
                email,
                verified: false,
                operator: true,
                signed_up_at: clock::at(1_000),
                locks: BTreeMap::from([(
                    LockKind::Operator,
                    Lock {
                        reason,
                        since: clock::at(3_000),
                    }
                )]),
                second_factor: false,
                deletion: None,
            }
        );

        // when: its address is verified
        account.apply(&AccountEvent::EmailVerified, &stamped(4, 4_000));

        // then: its summary at the next version tells it verified
        assert!(AccountSummary::of(id, Version::of(4), &account).verified);
    }
}
