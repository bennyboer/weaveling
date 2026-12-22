use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::AccountId;
use notifications_core::{
    CatalogError, Channel, Gone, GuestLink, InMemoryKnownProjects, KnownProjects, NoticeCatalog,
    NoticeId, NoticeSummary, ProjectLink, Subject,
};
use time::OffsetDateTime;
use transacting::Transaction;

/// The list of notices, in memory.
/// The notices of a project deleted in what is kept of the projects are listed no more.
pub struct InMemoryNoticeCatalog {
    kept: Arc<RwLock<HashMap<NoticeId, NoticeSummary>>>,
    projects: Arc<dyn KnownProjects>,
    forgotten: Arc<RwLock<HashMap<NoticeId, OffsetDateTime>>>,
    gone: Arc<RwLock<HashMap<Gone, OffsetDateTime>>>,
    claims: Arc<RwLock<HashMap<(NoticeId, Channel), OffsetDateTime>>>,
}

impl Default for InMemoryNoticeCatalog {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryNoticeCatalog {
    /// A list beside a store of the projects of its own.
    pub fn new() -> Self {
        Self::beside(Arc::new(InMemoryKnownProjects::new()))
    }

    /// A list beside the store of the projects the feature keeps, as the tables lie side by side in a database.
    pub fn beside(projects: Arc<dyn KnownProjects>) -> Self {
        Self {
            kept: Arc::default(),
            projects,
            forgotten: Arc::default(),
            gone: Arc::default(),
            claims: Arc::default(),
        }
    }

    /// The account's notices that reach it by a channel and are not dismissed, in no order.
    async fn all_open_for(
        &self,
        account: &AccountId,
        channel: Channel,
    ) -> Result<Vec<NoticeSummary>, CatalogError> {
        let open: Vec<NoticeSummary> = self
            .read()
            .values()
            .filter(|summary| {
                summary.account.as_ref() == Some(account)
                    && summary.channels.contains(&channel)
                    && summary.dismissed_at.is_none()
            })
            .cloned()
            .collect();
        let deleted = self.deleted_among(&open).await?;

        Ok(open
            .into_iter()
            .filter(|summary| !is_of_one_of(summary, &deleted))
            .collect())
    }

    /// Those of the projects the notices are about that were deleted.
    async fn deleted_among(
        &self,
        summaries: &[NoticeSummary],
    ) -> Result<HashSet<String>, CatalogError> {
        let projects: Vec<&str> = summaries
            .iter()
            .filter_map(|summary| summary.about.project())
            .map(ProjectLink::as_str)
            .collect();

        self.projects
            .deleted_among(None, &projects)
            .await
            .map_err(CatalogError::backend)
    }

    fn read(&self) -> RwLockReadGuard<'_, HashMap<NoticeId, NoticeSummary>> {
        self.kept.read().expect("notice catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, HashMap<NoticeId, NoticeSummary>> {
        self.kept.write().expect("notice catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let kept = self
            .kept
            .read()
            .expect("notice catalog lock poisoned")
            .clone();
        let into_kept = self.kept.clone();
        let forgotten = self
            .forgotten
            .read()
            .expect("notice catalog lock poisoned")
            .clone();
        let gone = self
            .gone
            .read()
            .expect("notice catalog lock poisoned")
            .clone();
        let into_forgotten = self.forgotten.clone();
        let into_gone = self.gone.clone();
        let claims = self
            .claims
            .read()
            .expect("notice catalog lock poisoned")
            .clone();
        let into_claims = self.claims.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into_kept.write().expect("notice catalog lock poisoned") = kept;
            *into_forgotten
                .write()
                .expect("notice catalog lock poisoned") = forgotten;
            *into_gone.write().expect("notice catalog lock poisoned") = gone;
            *into_claims.write().expect("notice catalog lock poisoned") = claims;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl NoticeCatalog for InMemoryNoticeCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &NoticeSummary,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if self
            .forgotten
            .read()
            .expect("notice catalog lock poisoned")
            .contains_key(&summary.id)
        {
            return Ok(());
        }
        let mut kept = self.write();
        if kept
            .get(&summary.id)
            .is_none_or(|known| known.version < summary.version)
        {
            kept.insert(summary.id, summary.clone());
        }

        Ok(())
    }

    async fn open_for(
        &self,
        account: &AccountId,
        channel: Channel,
        at_most: u64,
    ) -> Result<Vec<NoticeSummary>, CatalogError> {
        let mut open = self.all_open_for(account, channel).await?;
        open.sort_by_key(|summary| Reverse((summary.noted_at, summary.id)));
        open.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));

        Ok(open)
    }

    async fn count_open_for(
        &self,
        account: &AccountId,
        channel: Channel,
    ) -> Result<u64, CatalogError> {
        Ok(u64::try_from(self.all_open_for(account, channel).await?.len()).unwrap_or(u64::MAX))
    }

    async fn notices_of(
        &self,
        _transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        let mut theirs: Vec<NoticeId> = self
            .read()
            .values()
            .filter(|summary| summary.account.as_ref() == Some(account))
            .map(|summary| summary.id)
            .collect();
        theirs.sort();

        Ok(theirs)
    }

    async fn notices_about(
        &self,
        _transaction: &mut Transaction,
        subject: &Subject,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        let mut about: Vec<NoticeId> = self
            .read()
            .values()
            .filter(|summary| summary.about.subject().as_ref() == Some(subject))
            .map(|summary| summary.id)
            .collect();
        about.sort();

        Ok(about)
    }

    async fn notices_of_guest(
        &self,
        _transaction: &mut Transaction,
        guest: &GuestLink,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        let mut of: Vec<NoticeId> = self
            .read()
            .values()
            .filter(|summary| summary.about.guest() == Some(guest))
            .map(|summary| summary.id)
            .collect();
        of.sort();

        Ok(of)
    }
    async fn lay_tombstone_of(
        &self,
        transaction: &mut Transaction,
        gone: &Gone,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.gone
            .write()
            .expect("notice catalog lock poisoned")
            .entry(gone.clone())
            .or_insert(at);

        Ok(())
    }

    async fn has_tombstone_of(
        &self,
        _within: Option<&mut Transaction>,
        gone: &Gone,
    ) -> Result<bool, CatalogError> {
        Ok(self
            .gone
            .read()
            .expect("notice catalog lock poisoned")
            .contains_key(gone))
    }

    async fn accounts_noticed_about(
        &self,
        _transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<Vec<AccountId>, CatalogError> {
        let mut noticed: Vec<AccountId> = self
            .read()
            .values()
            .filter(|summary| {
                summary.dismissed_at.is_none() && summary.about.project() == Some(project)
            })
            .filter_map(|summary| summary.account.clone())
            .collect();
        noticed.sort_by(|one, other| one.as_str().cmp(other.as_str()));
        noticed.dedup();

        Ok(noticed)
    }

    async fn due_for_forgetting(
        &self,
        dismissed_before: OffsetDateTime,
        noted_before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        let kept: Vec<NoticeSummary> = self.read().values().cloned().collect();
        let deleted = self.deleted_among(&kept).await?;
        let mut due: Vec<NoticeId> = kept
            .iter()
            .filter(|summary| match summary.dismissed_at {
                Some(dismissed_at) => dismissed_at < dismissed_before,
                None => summary.noted_at < noted_before,
            } || is_of_one_of(summary, &deleted))
            .map(|summary| summary.id)
            .collect();
        due.sort();
        due.truncate(at_most);

        Ok(due)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.forgotten
            .write()
            .expect("notice catalog lock poisoned")
            .entry(*notice)
            .or_insert(at);
        self.write().remove(notice);
        self.claims
            .write()
            .expect("notice catalog lock poisoned")
            .retain(|(claimed, _), _| claimed != notice);

        Ok(())
    }

    async fn remember_claim(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        channel: Channel,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.claims
            .write()
            .expect("notice catalog lock poisoned")
            .entry((*notice, channel))
            .or_insert(at);

        Ok(())
    }

    async fn forget_claim(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        channel: Channel,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.claims
            .write()
            .expect("notice catalog lock poisoned")
            .remove(&(*notice, channel));

        Ok(())
    }

    async fn claimed_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<(NoticeId, Channel)>, CatalogError> {
        let mut held: Vec<(OffsetDateTime, NoticeId, Channel)> = self
            .claims
            .read()
            .expect("notice catalog lock poisoned")
            .iter()
            .filter(|(_, claimed_at)| **claimed_at < before)
            .map(|((notice, channel), claimed_at)| (*claimed_at, *notice, *channel))
            .collect();
        held.sort();

        Ok(held
            .into_iter()
            .take(at_most)
            .map(|(_, notice, channel)| (notice, channel))
            .collect())
    }

    async fn forget_notice_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut forgotten = self
            .forgotten
            .write()
            .expect("notice catalog lock poisoned");
        let mut old: Vec<(OffsetDateTime, NoticeId)> = forgotten
            .iter()
            .filter(|(_, laid_at)| **laid_at < before)
            .map(|(notice, laid_at)| (*laid_at, *notice))
            .collect();
        old.sort();
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, notice) in &old {
            forgotten.remove(notice);
        }

        Ok(old.len() as u64)
    }

    async fn forget_subject_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut gone = self.gone.write().expect("notice catalog lock poisoned");
        let mut old: Vec<(OffsetDateTime, Gone)> = gone
            .iter()
            .filter(|(_, laid_at)| **laid_at < before)
            .map(|(what, laid_at)| (*laid_at, what.clone()))
            .collect();
        old.sort_by_key(|(laid_at, _)| *laid_at);
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, key) in &old {
            gone.remove(key);
        }

        Ok(old.len() as u64)
    }
}

/// Whether a notice is about one of the projects given.
fn is_of_one_of(summary: &NoticeSummary, projects: &HashSet<String>) -> bool {
    summary
        .about
        .project()
        .is_some_and(|project| projects.contains(project.as_str()))
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;

    struct InMemory(
        InMemoryNoticeCatalog,
        Arc<InMemoryKnownProjects>,
        InMemoryTransactions,
    );

    #[async_trait]
    impl crate::suite::Workbench for InMemory {
        type Store = InMemoryNoticeCatalog;

        async fn setup() -> Self {
            let projects = Arc::new(InMemoryKnownProjects::new());

            Self(
                InMemoryNoticeCatalog::beside(projects.clone()),
                projects,
                InMemoryTransactions::new(),
            )
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn projects(&self) -> &dyn KnownProjects {
            &*self.1
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
