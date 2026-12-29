use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use authorizing::{AccessWatch, Act, Authorizer};
use clock::Clock;
use eventsourcing::Agent;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::catalog::WordCountCatalog;
use crate::error::StatisticsError;
use crate::link::{ProjectLink, SceneLink};
use crate::word_count::WordCount;

/// What statistics keeps of its own: its list of word counts, the tombstones of deleted scenes, and the transactions they are written in.
pub struct StatisticsStores {
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn WordCountCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
}

#[derive(Clone)]
pub struct StatisticsCore {
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn WordCountCatalog>,
    tombstones: Arc<dyn Tombstones>,
    access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
}

impl StatisticsCore {
    pub fn new(
        stores: StatisticsStores,
        access: AccessAuthorizer,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let StatisticsStores {
            transactions,
            catalog,
            tombstones,
        } = stores;

        Self {
            transactions,
            catalog,
            tombstones,
            access,
            authorizer,
            clock,
        }
    }

    pub async fn word_counts(
        &self,
        project: &str,
        agent: &Agent,
    ) -> Result<Vec<WordCount>, StatisticsError> {
        self.assert_may_read(project, agent).await?;

        Ok(self.catalog.in_project(&ProjectLink::from(project)).await?)
    }

    pub async fn may_follow(&self, project: &str, agent: &Agent) -> Result<bool, StatisticsError> {
        Ok(self.authorizer.may(None, agent, Act::Read, project).await?)
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }

    /// Refuses unless the agent may read the project, as if it were not there.
    async fn assert_may_read(&self, project: &str, agent: &Agent) -> Result<(), StatisticsError> {
        if !self.may_follow(project, agent).await? {
            return Err(StatisticsError::ProjectNotThere);
        }

        Ok(())
    }

    pub async fn remember_word_count(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        project: &str,
        words: u64,
        version: u64,
    ) -> Result<(), StatisticsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .keep(
                    transaction,
                    &SceneLink::from(scene),
                    &ProjectLink::from(project),
                    words,
                    version,
                )
                .await?;

            Ok(())
        })
    }

    /// Notes whether a scene lies in the trash, as told at the scene's version.
    /// Its count is left out of its project's counts while it lies there.
    pub async fn note_trashing(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), StatisticsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .note_trashing(transaction, &SceneLink::from(scene), in_the_trash, version)
                .await?;

            Ok(())
        })
    }

    pub async fn forget_scene(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        at: OffsetDateTime,
    ) -> Result<(), StatisticsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .forget_scene(transaction, &SceneLink::from(scene), at)
                .await?;

            Ok(())
        })
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, StatisticsError> {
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
impl KeepsAccess for StatisticsCore {
    type Refused = StatisticsError;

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
