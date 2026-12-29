use std::sync::atomic::{AtomicUsize, Ordering};

use access::{AccessError, InMemoryAccess, KnownAccess, Role};
use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use time::OffsetDateTime;
use transactions::Transaction;

/// Who is a member of which project in which role, kept in memory, counting how often a role is asked for,
/// so a test tells how often whoever may read a project was asked.
#[derive(Default)]
pub struct CountedAccess {
    kept: InMemoryAccess,
    roles_asked: AtomicUsize,
}

impl CountedAccess {
    /// How often a role was asked for so far.
    pub fn roles_asked(&self) -> usize {
        self.roles_asked.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl KnownAccess for CountedAccess {
    async fn remember_role(
        &self,
        transaction: &mut Transaction,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_role(transaction, project, account, version, role, at)
            .await
    }

    async fn remember_disbanded(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_disbanded(transaction, project, version, at)
            .await
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_trash(transaction, project, version, in_the_trash)
            .await
    }

    async fn remember_operator(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        operator: bool,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_operator(transaction, account, version, operator, at)
            .await
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccessError> {
        self.kept
            .forget_tombstones_laid_before(transaction, before, at_most)
            .await
    }

    async fn role_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Role>, AccessError> {
        self.roles_asked.fetch_add(1, Ordering::SeqCst);

        self.kept.role_of(within, project, account).await
    }

    async fn membership_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError> {
        self.roles_asked.fetch_add(1, Ordering::SeqCst);

        self.kept
            .membership_version_of(within, project, account)
            .await
    }

    async fn leaving_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError> {
        self.roles_asked.fetch_add(1, Ordering::SeqCst);

        self.kept.leaving_version_of(within, project, account).await
    }

    async fn is_in_the_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError> {
        self.kept.is_in_the_trash(within, project).await
    }

    async fn is_heard_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError> {
        self.kept.is_heard_of(within, project).await
    }

    async fn projects_of(&self, account: &AccountId) -> Result<Vec<String>, AccessError> {
        self.kept.projects_of(account).await
    }

    async fn trash_owned_by(&self, account: &AccountId) -> Result<Vec<String>, AccessError> {
        self.kept.trash_owned_by(account).await
    }

    async fn share_a_project(
        &self,
        one: &AccountId,
        other: &AccountId,
    ) -> Result<bool, AccessError> {
        self.kept.share_a_project(one, other).await
    }

    async fn operates(&self, account: &AccountId) -> Result<bool, AccessError> {
        self.kept.operates(account).await
    }

    async fn owners_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError> {
        self.kept.owners_of(project).await
    }

    async fn members_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError> {
        self.kept.members_of(project).await
    }
}
