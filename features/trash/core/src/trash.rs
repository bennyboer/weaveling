use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use authorizing::{Act, Authorizer};
use clock::Clock;
use eventsourcing::Agent;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::catalog::TrashList;
use crate::error::TrashError;
use crate::listed::{Kind, Listed, ProjectLink};

/// What the trash keeps of its own: its list, the tombstones of things deleted for good, and the transactions they are written in.
pub struct TrashStores {
    pub transactions: Arc<dyn Transactions>,
    pub list: Arc<dyn TrashList>,
    pub tombstones: Arc<dyn Tombstones>,
}

#[derive(Clone)]
pub struct TrashCore {
    transactions: Arc<dyn Transactions>,
    list: Arc<dyn TrashList>,
    tombstones: Arc<dyn Tombstones>,
    access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
}

impl TrashCore {
    pub fn new(
        stores: TrashStores,
        access: AccessAuthorizer,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let TrashStores {
            transactions,
            list,
            tombstones,
        } = stores;

        Self {
            transactions,
            list,
            tombstones,
            access,
            authorizer,
            clock,
        }
    }

    /// The things in the project's trash, the newest first, for whoever may read the project.
    pub async fn in_project(
        &self,
        project: &str,
        agent: &Agent,
    ) -> Result<Vec<Listed>, TrashError> {
        self.assert_may_read(project, agent).await?;

        Ok(self.list.in_project(&ProjectLink::from(project)).await?)
    }

    /// Refuses unless the agent may read the project, as if it were not there.
    async fn assert_may_read(&self, project: &str, agent: &Agent) -> Result<(), TrashError> {
        if !self.authorizer.may(None, agent, Act::Read, project).await? {
            return Err(TrashError::ProjectNotThere);
        }

        Ok(())
    }

    pub async fn remember_trashed(
        &self,
        within: Option<&mut Transaction>,
        listed: &Listed,
        version: u64,
    ) -> Result<(), TrashError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.list.put_in(transaction, listed, version).await?;

            Ok(())
        })
    }

    pub async fn remember_restored(
        &self,
        within: Option<&mut Transaction>,
        kind: Kind,
        id: &str,
        project: &str,
        version: u64,
    ) -> Result<(), TrashError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.list
                .take_out(transaction, kind, id, &ProjectLink::from(project), version)
                .await?;

            Ok(())
        })
    }

    pub async fn forget(
        &self,
        within: Option<&mut Transaction>,
        kind: Kind,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), TrashError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.list.forget(transaction, kind, id, at).await?;

            Ok(())
        })
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, TrashError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let forgotten = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(forgotten + access)
        })
    }
}

/// The stored roles decide who may see what.
impl KeepsAccess for TrashCore {
    type Refused = TrashError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}
