use std::error::Error;

use async_trait::async_trait;
use clock::Clock;
use eventsourcing::{AccountId, Version};
use transactions::{Failure, LostRace, Transaction, Transactions};

use crate::{AccessAuthorizer, AccessError, Role};

/// The access updates a feature's core receives: who may do what in its projects.
///
/// The listeners laid out by the contracts that tell of access call these methods.
/// This way every feature receives the updates in the same way, and the compiler checks that each core handles them.
#[async_trait]
pub trait HearsAccess: Send + Sync {
    type Refused: Error + Send + Sync + 'static;

    /// An account's role in a project, as the project's members reported it at a version.
    /// No role means the account is no longer a member.
    async fn remember_role(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
    ) -> Result<(), Self::Refused>;

    /// The members of a project were disbanded, because the project was deleted.
    async fn remember_disbanded(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
    ) -> Result<(), Self::Refused>;

    /// Whether a project is in the trash, as the projects reported it at a version.
    async fn remember_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), Self::Refused>;
}

/// The updates a feature's core receives about who runs the instance.
///
/// The listener laid out by the accounts' contract calls this, in features that ask for it.
#[async_trait]
pub trait HearsOperators: Send + Sync {
    type Refused: Error + Send + Sync + 'static;

    /// Whether an account runs the instance, as the accounts reported it at a version.
    async fn remember_operator(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
        operator: bool,
    ) -> Result<(), Self::Refused>;
}

/// A feature's core that keeps who may do what in its projects.
///
/// It hands over where it keeps access, its transactions and its clock, and hears every access update
/// through them in the same way, so no core writes the hearing again.
#[async_trait]
pub trait KeepsAccess: Send + Sync {
    /// The core's own refusal, which an access store's failure and a transaction's failure become.
    type Refused: Error + From<AccessError> + From<Failure> + LostRace + Send + Sync + 'static;

    fn kept_access(&self) -> &AccessAuthorizer;

    fn transactions(&self) -> &dyn Transactions;

    fn clock(&self) -> &dyn Clock;

    /// What the core undoes when an account is told gone from a project at a version, in the transaction
    /// that keeps the leaving, even when it is heard after the account joined again. Nothing, unless the core says.
    async fn membership_ended(
        &self,
        _transaction: &mut Transaction,
        _project: &str,
        _account: &AccountId,
        _version: Version,
    ) -> Result<(), Self::Refused> {
        Ok(())
    }

    /// What the core does once a project is told in the trash or out of it at a version, in the transaction
    /// that keeps it, such as telling whoever follows something of that project. Nothing, unless the core says.
    async fn trash_changed(
        &self,
        _transaction: &mut Transaction,
        _project: &str,
        _version: Version,
    ) -> Result<(), Self::Refused> {
        Ok(())
    }
}

#[async_trait]
impl<T: KeepsAccess> HearsAccess for T {
    type Refused = T::Refused;

    /// Stores an account's role in a project, or that the account is no longer a member,
    /// as the members feature reported it at a version.
    async fn remember_role(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
    ) -> Result<(), T::Refused> {
        transactions::joining!(self.transactions(), within, |transaction| {
            self.kept_access()
                .remember_role(
                    transaction,
                    project,
                    account,
                    version,
                    role,
                    self.clock().now(),
                )
                .await?;
            if role.is_none() {
                self.membership_ended(transaction, project, account, version)
                    .await?;
            }

            Ok::<_, T::Refused>(())
        })
    }

    /// Stores that a project's members were disbanded because the project was deleted.
    /// After this, nobody is a member of the project.
    async fn remember_disbanded(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
    ) -> Result<(), T::Refused> {
        transactions::joining!(self.transactions(), within, |transaction| {
            self.kept_access()
                .remember_disbanded(transaction, project, version, self.clock().now())
                .await?;

            Ok::<_, T::Refused>(())
        })
    }

    /// Stores whether a project is in the trash, as the projects feature reported it at a version.
    async fn remember_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), T::Refused> {
        transactions::joining!(self.transactions(), within, |transaction| {
            self.kept_access()
                .remember_trash(transaction, project, version, in_the_trash)
                .await?;
            self.trash_changed(transaction, project, version).await?;

            Ok::<_, T::Refused>(())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use clock::FixedClock;
    use transactions::InMemoryTransactions;

    use super::*;
    use crate::InMemoryAccess;

    #[derive(Debug, thiserror::Error)]
    enum Refused {
        #[error(transparent)]
        Access(#[from] AccessError),
        #[error(transparent)]
        Failed(#[from] Failure),
    }

    impl LostRace for Refused {
        fn lost_race(&self) -> bool {
            matches!(self, Refused::Failed(failure) if failure.lost_race())
        }
    }

    /// A core that notes each membership it is told ended, and each change of a project's trash.
    struct NotingCore {
        access: AccessAuthorizer,
        transactions: InMemoryTransactions,
        clock: FixedClock,
        ended: Mutex<Vec<(String, AccountId, u64)>>,
        trash: Mutex<Vec<(String, u64)>>,
    }

    impl NotingCore {
        fn new() -> Self {
            Self {
                access: AccessAuthorizer::new(Arc::new(InMemoryAccess::new())),
                transactions: InMemoryTransactions::new(),
                clock: FixedClock::new(time::OffsetDateTime::UNIX_EPOCH),
                ended: Mutex::new(Vec::new()),
                trash: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl KeepsAccess for NotingCore {
        type Refused = Refused;

        fn kept_access(&self) -> &AccessAuthorizer {
            &self.access
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        fn clock(&self) -> &dyn Clock {
            &self.clock
        }

        async fn membership_ended(
            &self,
            _transaction: &mut Transaction,
            project: &str,
            account: &AccountId,
            version: Version,
        ) -> Result<(), Refused> {
            self.ended.lock().expect("a lock poisoned").push((
                project.to_owned(),
                account.clone(),
                version.count(),
            ));

            Ok(())
        }

        async fn trash_changed(
            &self,
            _transaction: &mut Transaction,
            project: &str,
            version: Version,
        ) -> Result<(), Refused> {
            self.trash
                .lock()
                .expect("a lock poisoned")
                .push((project.to_owned(), version.count()));

            Ok(())
        }
    }

    #[tokio::test]
    async fn a_core_hears_a_project_put_in_the_trash_and_taken_out_once_it_is_kept() {
        // given: a core that keeps access
        let core = NotingCore::new();

        // when: the loom is put in the trash at 3 and restored at 4
        core.remember_trash(None, "project_loom", Version::of(3), true)
            .await
            .expect("the trash is kept");
        core.remember_trash(None, "project_loom", Version::of(4), false)
            .await
            .expect("the trash is kept");

        // then: the core heard of both, once each was kept
        assert_eq!(
            *core.trash.lock().expect("a lock poisoned"),
            vec![
                ("project_loom".to_owned(), 3),
                ("project_loom".to_owned(), 4)
            ]
        );
        assert!(
            !core
                .access
                .lies_in_the_trash("project_loom")
                .await
                .expect("reading succeeds"),
            "what the core heard of was kept first"
        );
    }

    #[tokio::test]
    async fn a_core_hears_each_leaving_even_one_heard_after_joining_again() {
        // given: a core that keeps access, and Bo an author of the loom
        let core = NotingCore::new();
        let bo = AccountId::from("account_bo");
        core.remember_role(
            None,
            "project_loom",
            &bo,
            Version::of(2),
            Some(Role::Author),
        )
        .await
        .expect("a role is kept");

        // when: he joins again at 6, and his leaving at 4 is heard after
        core.remember_role(
            None,
            "project_loom",
            &bo,
            Version::of(6),
            Some(Role::Author),
        )
        .await
        .expect("a role is kept");
        core.remember_role(None, "project_loom", &bo, Version::of(4), None)
            .await
            .expect("a leaving is kept");

        // then: the core heard of that leaving alone, though it came late
        assert_eq!(
            *core.ended.lock().expect("a lock poisoned"),
            vec![("project_loom".to_owned(), bo, 4)]
        );
    }
}
