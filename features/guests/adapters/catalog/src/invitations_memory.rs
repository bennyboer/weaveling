use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use guests_core::{
    CatalogError, GuestInvitationCatalog, GuestInvitationId, GuestInvitationSummary, LinkToken,
    ProjectLink, Subject,
};
use time::OffsetDateTime;
use transacting::Transaction;

/// The invitations to each subject, in memory, with a tombstone for each one forgotten.
#[derive(Default, Clone)]
pub struct InMemoryGuestInvitationCatalog {
    kept: Arc<Mutex<Invitations>>,
}

#[derive(Default, Clone)]
struct Invitations {
    listed: HashMap<GuestInvitationId, GuestInvitationSummary>,
    forgotten: HashMap<GuestInvitationId, OffsetDateTime>,
    members_gone: HashMap<(ProjectLink, AccountId), Version>,
    members_gone_laid: HashMap<(ProjectLink, AccountId), OffsetDateTime>,
}

impl InMemoryGuestInvitationCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn held(&self) -> MutexGuard<'_, Invitations> {
        self.kept.lock().expect("a guests list lock poisoned")
    }
}

#[async_trait]
impl GuestInvitationCatalog for InMemoryGuestInvitationCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &GuestInvitationSummary,
    ) -> Result<(), CatalogError> {
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        if kept.forgotten.contains_key(&summary.id) {
            return Ok(());
        }
        if kept
            .listed
            .values()
            .any(|other| other.token == summary.token && other.id != summary.id)
        {
            return Err(CatalogError::Backend(
                "another invitation's link ends with the same token".into(),
            ));
        }
        if kept
            .listed
            .get(&summary.id)
            .is_none_or(|known| known.version < summary.version)
        {
            kept.listed.insert(summary.id, summary.clone());
        }

        Ok(())
    }

    async fn invitations_on(
        &self,
        _within: Option<&mut Transaction>,
        subject: &Subject,
    ) -> Result<Vec<GuestInvitationSummary>, CatalogError> {
        let mut on: Vec<GuestInvitationSummary> = self
            .held()
            .listed
            .values()
            .filter(|summary| summary.subject == *subject && summary.deleted_at.is_none())
            .cloned()
            .collect();
        on.sort_by_key(|summary| (!summary.stands(), Reverse((summary.issued_at, summary.id))));

        Ok(on)
    }

    async fn with_token(
        &self,
        token: &LinkToken,
    ) -> Result<Option<GuestInvitationSummary>, CatalogError> {
        Ok(self
            .held()
            .listed
            .values()
            .find(|summary| summary.token == *token)
            .cloned())
    }

    async fn standing_issued_before_leaving(
        &self,
        _within: Option<&mut Transaction>,
        account: &AccountId,
        project: &ProjectLink,
        leaving_version: Version,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        let mut standing: Vec<GuestInvitationId> = self
            .held()
            .listed
            .values()
            .filter(|summary| {
                summary.project == *project
                    && summary.issued_by.as_ref() == Some(account)
                    && summary.withdrawn_at.is_none()
                    && summary.deleted_at.is_none()
                    && summary
                        .issuer_membership_version
                        .is_none_or(|version| version < leaving_version)
            })
            .map(|summary| summary.id)
            .collect();
        standing.sort();

        Ok(standing)
    }

    async fn remember_member_gone(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        project: &ProjectLink,
        leaving_version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        let gone = (project.clone(), account.clone());
        if kept
            .members_gone
            .get(&gone)
            .is_none_or(|known| *known < leaving_version)
        {
            kept.members_gone.insert(gone.clone(), leaving_version);
            kept.members_gone_laid.insert(gone, at);
        }

        Ok(())
    }

    async fn leaving_version_of(
        &self,
        _within: Option<&mut Transaction>,
        account: &AccountId,
        project: &ProjectLink,
    ) -> Result<Option<Version>, CatalogError> {
        Ok(self
            .held()
            .members_gone
            .get(&(project.clone(), account.clone()))
            .copied())
    }

    async fn forget_members_gone_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        let forgotten =
            crate::memory::oldest_forgotten(&mut kept.members_gone_laid, before, at_most);
        let Invitations {
            members_gone,
            members_gone_laid,
            ..
        } = &mut *kept;
        members_gone.retain(|gone, _| members_gone_laid.contains_key(gone));

        Ok(forgotten)
    }

    async fn withdrawn_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        let mut due: Vec<GuestInvitationId> = self
            .held()
            .listed
            .values()
            .filter(|summary| {
                summary.deleted_at.is_none()
                    && summary
                        .withdrawn_at
                        .is_some_and(|withdrawn_at| withdrawn_at < before)
            })
            .map(|summary| summary.id)
            .collect();
        due.sort();
        due.truncate(at_most);

        Ok(due)
    }

    async fn deleted_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        let mut due: Vec<GuestInvitationId> = self
            .held()
            .listed
            .values()
            .filter(|summary| {
                summary
                    .deleted_at
                    .is_some_and(|deleted_at| deleted_at < before)
            })
            .map(|summary| summary.id)
            .collect();
        due.sort();
        due.truncate(at_most);

        Ok(due)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &GuestInvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        kept.listed.remove(id);
        kept.forgotten.entry(*id).or_insert(at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();

        Ok(crate::memory::oldest_forgotten(
            &mut kept.forgotten,
            before,
            at_most,
        ))
    }
}
