use ::access::{AccessAuthorizer, KeepsAccess};
use async_trait::async_trait;
use clock::Clock;
use eventsourcing::{AccountId, Agent, Version};
use transactions::{Transaction, Transactions};

use crate::comments::CommentsCore;
use crate::error::CommentsError;
use crate::link::ProjectLink;

/// The stored roles decide who may read, work through and delete comments.
/// A member who leaves watches nothing in the project any more.
#[async_trait]
impl KeepsAccess for CommentsCore {
    type Refused = CommentsError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }

    /// Ends the watches of an account gone from a project, unless it may read the project again,
    /// as a leaving heard after it joined again ends nothing.
    async fn membership_ended(
        &self,
        transaction: &mut Transaction,
        project: &str,
        account: &AccountId,
        _version: Version,
    ) -> Result<(), CommentsError> {
        let project = ProjectLink::from(project);
        if self
            .may_read(
                Some(&mut *transaction),
                &Agent::Account(account.clone()),
                &project,
            )
            .await?
        {
            return Ok(());
        }

        self.stop_watching_in(Some(transaction), account, &project)
            .await
    }
}
