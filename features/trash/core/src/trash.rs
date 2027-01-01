use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use authorizing::{Act, Authorizer, Verdict};
use clock::Clock;
use eventsourcing::Agent;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::catalog::TrashList;
use crate::error::TrashError;
use crate::listed::{After, Kind, Listed, ProjectLink};

/// What the trash keeps of its own: its list, the tombstones of things deleted for good, and the transactions they are written in.
pub struct TrashStores {
    pub transactions: Arc<dyn Transactions>,
    pub list: Arc<dyn TrashList>,
    pub tombstones: Arc<dyn Tombstones>,
}

/// The one way into the trash list: listing a project's trash, and keeping the list as the owning features tell it.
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

    /// A page of the things in the project's trash, the newest first, for its owners and authors.
    /// A comment its writer alone saw is listed to its writer alone.
    /// It starts after the place given, if any, and lists at most as many as asked for.
    pub async fn in_project(
        &self,
        project: &str,
        after: Option<&str>,
        at_most: usize,
        agent: &Agent,
    ) -> Result<Vec<Listed>, TrashError> {
        let after: Option<After> = after.map(str::parse).transpose()?;
        self.assert_may_change(project, agent).await?;

        Ok(self
            .list
            .in_project(
                &ProjectLink::from(project),
                agent.account(),
                after.as_ref(),
                at_most,
            )
            .await?)
    }

    /// Refuses unless the agent may change the project, as only its owners and authors restore what lies in its trash.
    /// A reader is refused as not an author, anyone else as if the project were not there.
    async fn assert_may_change(&self, project: &str, agent: &Agent) -> Result<(), TrashError> {
        match self
            .authorizer
            .verdict(None, agent, Act::Write, project)
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(TrashError::NotAnAuthor),
            Verdict::NotThere => Err(TrashError::ProjectNotThere),
        }
    }

    /// Lists a thing put into the trash, as its feature told it at the thing's version.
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

    /// Takes a restored thing off the list, as its feature told it at the thing's version.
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

    /// Forgets a thing deleted for good, and lays a tombstone so a late message does not list it again.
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

    /// Forgets the tombstones laid before the moment given, at most so many, and those of the access kept.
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
