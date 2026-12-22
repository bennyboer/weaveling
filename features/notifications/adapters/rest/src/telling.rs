use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use live::{Broadcaster, Teller};
use notifications_core::{
    CatalogError, Channel, Gone, GuestLink, KnownProjects, NoticeCatalog, NoticeId, NoticeSummary,
    ProjectLink, ProjectNames, ProjectParts, ProjectsError, Subject,
};
use time::OffsetDateTime;
use transacting::Transaction;

use crate::NoticeChanges;

pub struct TellingNotices {
    kept: Arc<dyn NoticeCatalog>,
    teller: Arc<Teller<NoticeChanges>>,
}

impl TellingNotices {
    pub fn around(kept: Arc<dyn NoticeCatalog>, broadcaster: Broadcaster<NoticeChanges>) -> Self {
        Self {
            kept,
            teller: Arc::new(Teller::new(broadcaster)),
        }
    }

    /// Tells the accounts with open notices about a project, once the transaction commits.
    pub(crate) async fn tell_noticed_about(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        let (teller, accounts, of) = (
            self.teller.clone(),
            self.kept
                .accounts_noticed_about(transaction, project)
                .await?,
            project.to_string(),
        );
        transaction.after_commit(async move {
            for account in accounts {
                teller.tell(NoticeChanges(account), &of, ());
            }
        });

        Ok(())
    }
}

#[async_trait]
impl NoticeCatalog for TellingNotices {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &NoticeSummary,
    ) -> Result<(), CatalogError> {
        self.kept.remember(transaction, summary).await?;
        let Some(account) = summary.account.clone() else {
            return Ok(());
        };
        let (teller, notice) = (self.teller.clone(), summary.id.to_string());
        transaction.after_commit(async move {
            teller.tell(NoticeChanges(account), &notice, ());
        });

        Ok(())
    }

    async fn open_for(
        &self,
        account: &AccountId,
        channel: Channel,
        at_most: u64,
    ) -> Result<Vec<NoticeSummary>, CatalogError> {
        self.kept.open_for(account, channel, at_most).await
    }

    async fn count_open_for(
        &self,
        account: &AccountId,
        channel: Channel,
    ) -> Result<u64, CatalogError> {
        self.kept.count_open_for(account, channel).await
    }

    async fn notices_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        self.kept.notices_of(transaction, account).await
    }

    async fn notices_about(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        self.kept.notices_about(transaction, subject).await
    }

    async fn notices_of_guest(
        &self,
        transaction: &mut Transaction,
        guest: &GuestLink,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        self.kept.notices_of_guest(transaction, guest).await
    }

    async fn accounts_noticed_about(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<Vec<AccountId>, CatalogError> {
        self.kept.accounts_noticed_about(transaction, project).await
    }

    async fn due_for_forgetting(
        &self,
        dismissed_before: OffsetDateTime,
        noted_before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        self.kept
            .due_for_forgetting(dismissed_before, noted_before, at_most)
            .await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept.forget(transaction, notice, at).await
    }

    async fn remember_claim(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        channel: Channel,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept
            .remember_claim(transaction, notice, channel, at)
            .await
    }

    async fn forget_claim(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        channel: Channel,
    ) -> Result<(), CatalogError> {
        self.kept.forget_claim(transaction, notice, channel).await
    }

    async fn claimed_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<(NoticeId, Channel)>, CatalogError> {
        self.kept.claimed_before(before, at_most).await
    }

    async fn forget_notice_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.kept
            .forget_notice_tombstones_laid_before(transaction, before, at_most)
            .await
    }
    async fn lay_tombstone_of(
        &self,
        transaction: &mut Transaction,
        gone: &Gone,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept.lay_tombstone_of(transaction, gone, at).await
    }

    async fn has_tombstone_of(
        &self,
        within: Option<&mut Transaction>,
        gone: &Gone,
    ) -> Result<bool, CatalogError> {
        self.kept.has_tombstone_of(within, gone).await
    }

    async fn forget_subject_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.kept
            .forget_subject_tombstones_laid_before(transaction, before, at_most)
            .await
    }
}

/// What notifications keeps of the projects, telling those with open notices about a project once it is deleted.
/// So their bell drops the notices of a project that is gone.
pub struct TellingProjects {
    kept: ProjectParts,
    notices: Arc<TellingNotices>,
}

impl TellingProjects {
    pub fn around(kept: ProjectParts, notices: Arc<TellingNotices>) -> Self {
        Self { kept, notices }
    }
}

#[async_trait]
impl KnownProjects for TellingProjects {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), ProjectsError> {
        self.kept
            .kept
            .remember_name(transaction, project, name, version)
            .await
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        in_the_trash: bool,
        version: Version,
    ) -> Result<(), ProjectsError> {
        self.kept
            .kept
            .remember_trash(transaction, project, in_the_trash, version)
            .await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), ProjectsError> {
        self.kept.kept.forget(transaction, project, at).await?;
        self.notices
            .tell_noticed_about(transaction, &ProjectLink::from(project))
            .await
            .map_err(ProjectsError::backend)
    }

    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError> {
        self.kept.kept.deleted_among(within, projects).await
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ProjectsError> {
        self.kept
            .kept
            .forget_tombstones_laid_before(transaction, before, at_most)
            .await
    }
}

#[async_trait]
impl ProjectNames for TellingProjects {
    async fn names_of(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashMap<String, String>, ProjectsError> {
        self.kept.names.names_of(within, projects).await
    }
}
