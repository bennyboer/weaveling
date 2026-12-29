use ::access::{AccessAuthorizer, KeepsAccess};
use async_trait::async_trait;
use clock::Clock;
use eventsourcing::{AccountId, Version};
use transactions::{Transaction, Transactions};

use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::subject::ProjectLink;

/// The stored roles decide who may share the project's subjects by links.
/// A member who leaves has the links they shared before withdrawn.
#[async_trait]
impl KeepsAccess for GuestsCore {
    type Refused = GuestsError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }

    async fn membership_ended(
        &self,
        transaction: &mut Transaction,
        project: &str,
        account: &AccountId,
        version: Version,
    ) -> Result<(), GuestsError> {
        self.withdraw_invitations_issued_before_leaving(
            transaction,
            account,
            &ProjectLink::from(project),
            version,
        )
        .await
    }
}
