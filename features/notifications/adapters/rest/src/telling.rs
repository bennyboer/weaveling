use std::sync::Arc;

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use live::{Broadcaster, Teller};
use notifications_core::{
    CatalogError, Channel, GuestLink, NoticeCatalog, NoticeId, NoticeSummary, Person, ProjectLink,
    ProjectName, SpokenLanguage, Subject,
};
use speech::Language;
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

    async fn remember_person(
        &self,
        transaction: &mut Transaction,
        person: &Person,
    ) -> Result<(), CatalogError> {
        self.kept.remember_person(transaction, person).await
    }

    async fn people(
        &self,
        within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<Vec<Person>, CatalogError> {
        self.kept.people(within, accounts).await
    }

    async fn account_at(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
    ) -> Result<Option<AccountId>, CatalogError> {
        self.kept.account_at(transaction, email).await
    }

    async fn remember_language(
        &self,
        transaction: &mut Transaction,
        spoken: &SpokenLanguage,
    ) -> Result<(), CatalogError> {
        self.kept.remember_language(transaction, spoken).await
    }

    async fn language_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<Language>, CatalogError> {
        self.kept.language_of(within, account).await
    }

    async fn forget_person(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError> {
        self.kept.forget_person(transaction, account).await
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

    async fn remember_project_name(
        &self,
        transaction: &mut Transaction,
        named: &ProjectName,
    ) -> Result<(), CatalogError> {
        self.kept.remember_project_name(transaction, named).await
    }

    async fn project_names(
        &self,
        projects: &[ProjectLink],
    ) -> Result<Vec<ProjectName>, CatalogError> {
        self.kept.project_names(projects).await
    }

    async fn lay_project_tombstone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept
            .lay_project_tombstone(transaction, project, at)
            .await?;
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

    async fn has_project_tombstone(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError> {
        self.kept.has_project_tombstone(within, project).await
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

    async fn forget_project_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.kept
            .forget_project_tombstones_laid_before(transaction, before, at_most)
            .await
    }
}
