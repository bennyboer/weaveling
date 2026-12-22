use std::error::Error;

use async_trait::async_trait;
use clock::Clock;
use eventsourcing::{AccountId, Version};
use transacting::{Failure, LostRace, Transaction, Transactions};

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
pub trait KeepsAccess: Send + Sync {
    /// The core's own refusal, which an access store's failure and a transaction's failure become.
    type Refused: Error + From<AccessError> + From<Failure> + LostRace + Send + Sync + 'static;

    fn kept_access(&self) -> &AccessAuthorizer;

    fn transactions(&self) -> &dyn Transactions;

    fn clock(&self) -> &dyn Clock;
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
        transacting::joining!(self.transactions(), within, |transaction| {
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
        transacting::joining!(self.transactions(), within, |transaction| {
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
        transacting::joining!(self.transactions(), within, |transaction| {
            self.kept_access()
                .remember_trash(transaction, project, version, in_the_trash)
                .await?;

            Ok::<_, T::Refused>(())
        })
    }
}
