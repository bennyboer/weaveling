use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use comments_core::{CatalogError, KnownProjectGuestLink, KnownProjectGuests};
use eventsourcing::GuestId;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// Whom their project knows the guests as, and whether they consent to be told of mentions by mail, in memory,
/// with a tombstone for each forgotten among the feature's tombstones.
#[derive(Debug)]
pub struct InMemoryKnownProjectGuests {
    known: Arc<RwLock<Kept>>,
    tombstones: InMemoryTombstones,
}

/// Whom a guest is known as, since when and at which version of them that was last told,
/// and whether they were let go of.
#[derive(Debug, Clone)]
struct KeptGuest {
    known: KnownProjectGuestLink,
    known_since: OffsetDateTime,
    version: u64,
    let_go: bool,
}

#[derive(Debug, Default, Clone)]
struct Kept {
    consents: HashMap<KnownProjectGuestLink, (bool, OffsetDateTime, u64)>,
    guests: HashMap<GuestId, KeptGuest>,
}

impl InMemoryKnownProjectGuests {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            known: Arc::default(),
            tombstones,
        }
    }

    /// Whether whom a project knows was forgotten at or after the time they were known since.
    async fn forgotten_since(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        known_since: OffsetDateTime,
    ) -> Result<bool, CatalogError> {
        Ok(self
            .tombstones
            .laid_at(
                Some(transaction),
                crate::tombstone_kinds::KNOWN_PROJECT_GUEST,
                known.as_str(),
            )
            .await
            .map_err(CatalogError::backend)?
            .is_some_and(|laid| laid >= known_since))
    }

    fn read(&self) -> RwLockReadGuard<'_, Kept> {
        self.known
            .read()
            .expect("known project guests lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Kept> {
        self.known
            .write()
            .expect("known project guests lock poisoned")
    }

    async fn keep_guest(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        known_since: OffsetDateTime,
        version: u64,
        let_go: bool,
    ) -> Result<(), CatalogError> {
        if self
            .forgotten_since(transaction, known, known_since)
            .await?
        {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        if kept
            .guests
            .get(guest)
            .is_some_and(|held| (held.known_since, held.version) >= (known_since, version))
        {
            return Ok(());
        }
        kept.guests.insert(
            guest.clone(),
            KeptGuest {
                known: known.clone(),
                known_since,
                version,
                let_go,
            },
        );

        Ok(())
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let known = self.read().clone();
        let into = self.known.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("known project guests lock poisoned") = known;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl KnownProjectGuests for InMemoryKnownProjectGuests {
    async fn keep_joined_guest(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.keep_guest(transaction, known, guest, known_since, version, false)
            .await
    }

    async fn keep_consent_to_mentions(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        consents: bool,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError> {
        if self
            .forgotten_since(transaction, known, known_since)
            .await?
        {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        if kept
            .consents
            .get(known)
            .is_none_or(|(_, kept_since, kept_version)| {
                (*kept_since, *kept_version) < (known_since, version)
            })
        {
            kept.consents
                .insert(known.clone(), (consents, known_since, version));
        }

        Ok(())
    }

    async fn let_go_of_guest(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.keep_guest(transaction, known, guest, known_since, version, true)
            .await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        {
            let mut kept = self.write();
            if kept
                .consents
                .get(known)
                .is_some_and(|(_, kept_since, _)| *kept_since <= at)
            {
                kept.consents.remove(known);
            }
            kept.guests
                .retain(|_, held| held.known != *known || held.known_since > at);
        }

        self.tombstones
            .lay_again(
                transaction,
                crate::tombstone_kinds::KNOWN_PROJECT_GUEST,
                known.as_str(),
                at,
            )
            .await
            .map_err(CatalogError::backend)
    }

    async fn told_of_mentions_among(
        &self,
        guests: &[GuestId],
    ) -> Result<HashSet<GuestId>, CatalogError> {
        let kept = self.read();

        Ok(guests
            .iter()
            .filter(|guest| {
                kept.guests
                    .get(guest)
                    .filter(|held| !held.let_go)
                    .and_then(|held| kept.consents.get(&held.known))
                    .is_some_and(|(consents, _, _)| *consents)
            })
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::workbench::Workbench;

    struct InMemory(
        InMemoryKnownProjectGuests,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownProjectGuests;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownProjectGuests::new(tombstones.clone()),
                InMemoryTransactions::new(),
                tombstones,
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.2
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::known_project_guests_suite::known_project_guests_conformance_tests!(InMemory);
}
