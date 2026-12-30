use std::collections::BTreeMap;
use std::error::Error;

use async_trait::async_trait;
use eventsourcing::Version;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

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
/// `disbanded_projects` keeps no personal data.
/// Whether projects are in the trash is kept by `projects-support`.
/// Kept so that operators can list accounts, and to know who must hand over a project.
/// Cleaned up: `catalogue-account` forgets an account's summary and holdings once it is deleted.
/// `forget-old-account-tombstones` forgets removed holdings and disbanded projects after a while.
/// It also forgets the tombstones the feature laid in its `tombstones`, such as those of deleted projects.
#[async_trait]
pub trait AccountCatalog: Send + Sync {
    /// Keeps an account's summary, unless a newer version is kept.
    /// A summary at the version kept is written again, so a rebuild mends what went wrong.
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

    /// The projects that the account is the last owner of, and that others are in.
    /// Disbanded projects are left out. Whether one is in the trash is not known here.
    /// They are ordered by project.
    async fn projects_to_hand_over(&self, account: &AccountId)
    -> Result<Vec<String>, CatalogError>;

    /// The projects two accounts are both in, none of them disbanded, ordered by project.
    /// Whether one is in the trash is not known here.
    async fn projects_shared(
        &self,
        one: &AccountId,
        other: &AccountId,
    ) -> Result<Vec<String>, CatalogError>;

    /// The ids of every account listed that come after `after`,
    /// at most `at_most` of them, in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<AccountId>,
        at_most: usize,
    ) -> Result<Vec<AccountId>, CatalogError>;

    /// How many accounts are listed.
    async fn count(&self) -> Result<u64, CatalogError>;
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
