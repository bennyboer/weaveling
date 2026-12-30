use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use guests_core::{
    AccessTokenDigest, CatalogError, GuestCatalog, GuestId, GuestInvitationId, GuestSummary,
    Subject,
};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// The guests who joined, in memory, with a tombstone for each one forgotten among the feature's tombstones.
#[derive(Clone)]
pub struct InMemoryGuestCatalog {
    kept: Arc<Mutex<Guests>>,
    tombstones: InMemoryTombstones,
}

#[derive(Default, Clone)]
struct Guests {
    listed: HashMap<GuestId, GuestSummary>,
    last_active: HashMap<GuestId, OffsetDateTime>,
}

impl InMemoryGuestCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            kept: Arc::default(),
            tombstones,
        }
    }

    fn kept(&self) -> MutexGuard<'_, Guests> {
        self.kept.lock().expect("the guests list lock poisoned")
    }

    /// Puts back what the list held, should the transaction be rolled back.
    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let held = self.kept().clone();
        let into = self.kept.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.lock().expect("the guests list lock poisoned") = held;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl GuestCatalog for InMemoryGuestCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &GuestSummary,
    ) -> Result<(), CatalogError> {
        let forgotten_at = self
            .tombstones
            .laid_at(
                Some(transaction),
                crate::tombstone_kinds::GUEST,
                &summary.id.to_string(),
            )
            .await
            .map_err(CatalogError::backend)?;
        if forgotten_at.is_some_and(|forgotten_at| summary.joined_at < forgotten_at) {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        if kept.listed.values().any(|other| {
            other.id != summary.id
                && other.who.access_token().is_some()
                && other.who.access_token() == summary.who.access_token()
        }) {
            return Err(CatalogError::Backend(
                "another guest has the same access token".into(),
            ));
        }
        if kept
            .listed
            .get(&summary.id)
            .is_none_or(|known| known.version <= summary.version)
        {
            kept.listed.insert(summary.id, summary.clone());
            kept.last_active
                .entry(summary.id)
                .or_insert(summary.joined_at);
        }

        Ok(())
    }

    async fn with_access_token(
        &self,
        digest: &AccessTokenDigest,
    ) -> Result<Option<GuestSummary>, CatalogError> {
        Ok(self
            .kept()
            .listed
            .values()
            .find(|summary| summary.who.access_token() == Some(digest))
            .cloned())
    }

    async fn joined_with(
        &self,
        invitation: &GuestInvitationId,
        email: &EmailAddress,
    ) -> Result<Option<GuestSummary>, CatalogError> {
        Ok(self
            .kept()
            .listed
            .values()
            .filter(|summary| {
                summary.invitation == *invitation && summary.who.email() == Some(email)
            })
            .max_by_key(|summary| (summary.joined_at, summary.id))
            .cloned())
    }

    async fn joined_by(&self, account: &AccountId) -> Result<Vec<GuestSummary>, CatalogError> {
        let mut joined: Vec<GuestSummary> = self
            .kept()
            .listed
            .values()
            .filter(|summary| summary.who.account() == Some(account))
            .cloned()
            .collect();
        joined.sort_by_key(|summary| Reverse((summary.joined_at, summary.id)));

        Ok(joined)
    }

    async fn joined_through(
        &self,
        invitation: &GuestInvitationId,
    ) -> Result<Vec<GuestId>, CatalogError> {
        let mut joined: Vec<GuestId> = self
            .kept()
            .listed
            .values()
            .filter(|summary| summary.invitation == *invitation)
            .map(|summary| summary.id)
            .collect();
        joined.sort();

        Ok(joined)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        {
            let mut kept = self.kept();
            kept.listed.remove(guest);
            kept.last_active.remove(guest);
        }

        self.tombstones
            .lay_again(
                transaction,
                crate::tombstone_kinds::GUEST,
                &guest.to_string(),
                at,
            )
            .await
            .map_err(CatalogError::backend)
    }

    async fn mark_active(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if let Some(last_active) = self.kept().last_active.get_mut(guest)
            && *last_active < at
        {
            *last_active = at;
        }

        Ok(())
    }

    async fn inactive_since(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError> {
        let kept = self.kept();
        let mut due: Vec<(OffsetDateTime, GuestId)> = kept
            .listed
            .values()
            .filter(|summary| summary.who.account().is_none())
            .filter_map(|summary| {
                kept.last_active
                    .get(&summary.id)
                    .map(|at| (*at, summary.id))
            })
            .filter(|(at, _)| *at < before)
            .collect();
        due.sort();
        due.truncate(at_most);

        Ok(due.into_iter().map(|(_, guest)| guest).collect())
    }

    async fn shut_out_unsettled_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError> {
        let mut due: Vec<(OffsetDateTime, GuestId)> = self
            .kept()
            .listed
            .values()
            .filter(|summary| !summary.shut_out_settled)
            .filter_map(|summary| summary.shut_out_at.map(|at| (at, summary.id)))
            .filter(|(at, _)| *at < before)
            .collect();
        due.sort();
        due.truncate(at_most);

        Ok(due.into_iter().map(|(_, guest)| guest).collect())
    }

    async fn guests_on(&self, subject: &Subject) -> Result<Vec<GuestSummary>, CatalogError> {
        let mut joined: Vec<GuestSummary> = self
            .kept()
            .listed
            .values()
            .filter(|summary| &summary.subject == subject)
            .cloned()
            .collect();
        joined.sort_by_key(|summary| (summary.joined_at, summary.id));

        Ok(joined)
    }

    async fn ids_after(
        &self,
        after: Option<GuestId>,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError> {
        let mut found: Vec<GuestId> = self
            .kept()
            .listed
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(GuestId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.kept().listed.len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use tombstones::{InMemoryTombstones, Tombstones};
    use transactions::{InMemoryTransactions, Transactions};

    use super::InMemoryGuestCatalog;
    use crate::guests_suite::Workbench;

    struct InMemory(
        InMemoryGuestCatalog,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryGuestCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryGuestCatalog::new(tombstones.clone()),
                tombstones,
                InMemoryTransactions::new(),
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.1
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::guests_suite::guests_conformance_tests!(InMemory);
}
