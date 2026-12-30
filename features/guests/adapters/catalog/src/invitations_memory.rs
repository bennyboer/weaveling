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
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// The invitations to each subject, in memory, with a tombstone for each one forgotten among the feature's own.
#[derive(Clone)]
pub struct InMemoryGuestInvitationCatalog {
    kept: Arc<Mutex<Invitations>>,
    tombstones: InMemoryTombstones,
}

#[derive(Default, Clone)]
struct Invitations {
    listed: HashMap<GuestInvitationId, GuestInvitationSummary>,
}

impl InMemoryGuestInvitationCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            kept: Arc::default(),
            tombstones,
        }
    }

    fn kept(&self) -> MutexGuard<'_, Invitations> {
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
        if self
            .tombstones
            .is_laid(
                Some(transaction),
                crate::tombstone_kinds::GUEST_INVITATION,
                &summary.id.to_string(),
            )
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.kept();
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
            .is_none_or(|known| known.version <= summary.version)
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
            .kept()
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
            .kept()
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
            .kept()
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

    async fn standing_issued_before(
        &self,
        before: OffsetDateTime,
        after: Option<&GuestInvitationId>,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        let mut due: Vec<GuestInvitationId> = self
            .kept()
            .listed
            .values()
            .filter(|summary| {
                summary.withdrawn_at.is_none()
                    && summary.deleted_at.is_none()
                    && summary.issued_at < before
                    && after.is_none_or(|after| summary.id > *after)
            })
            .map(|summary| summary.id)
            .collect();
        due.sort();
        due.truncate(at_most);

        Ok(due)
    }

    async fn withdrawn_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        let mut due: Vec<GuestInvitationId> = self
            .kept()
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
            .kept()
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
        self.kept().listed.remove(id);
        self.tombstones
            .lay(
                transaction,
                crate::tombstone_kinds::GUEST_INVITATION,
                &id.to_string(),
                at,
            )
            .await
            .map_err(CatalogError::backend)
    }

    async fn ids_after(
        &self,
        after: Option<GuestInvitationId>,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        let mut found: Vec<GuestInvitationId> = self
            .kept()
            .listed
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(GuestInvitationId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.kept().listed.len() as u64)
    }
}
