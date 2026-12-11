use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::GuestId;
use feedback_core::{CatalogError, KnownProjectGuestCatalog, KnownProjectGuestLink};
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

/// Whom their project knows the guests as, and whether they consent to be told of mentions by mail, in memory,
/// with a tombstone for each forgotten.
#[derive(Debug, Default)]
pub struct InMemoryKnownProjectGuestCatalog {
    known: Arc<RwLock<KnownProjectGuests>>,
}

#[derive(Debug, Default, Clone)]
struct KnownProjectGuests {
    consents: HashMap<KnownProjectGuestLink, (bool, OffsetDateTime, u64)>,
    guests: HashMap<GuestId, KnownProjectGuestLink>,
    tombstones: HashMap<KnownProjectGuestLink, OffsetDateTime>,
}

impl KnownProjectGuests {
    /// Whether whom a project knows was forgotten at or after the time something was told of them.
    fn forgotten_since(&self, known: &KnownProjectGuestLink, at: OffsetDateTime) -> bool {
        self.tombstones.get(known).is_some_and(|laid| *laid >= at)
    }
}

impl InMemoryKnownProjectGuestCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, KnownProjectGuests> {
        self.known
            .read()
            .expect("known project guests lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, KnownProjectGuests> {
        self.known
            .write()
            .expect("known project guests lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let known = self.read().clone();
        let into = self.known.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("known project guests lock poisoned") = known;
        })
        .map_err(unreachable)
    }
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

#[async_trait]
impl KnownProjectGuestCatalog for InMemoryKnownProjectGuestCatalog {
    async fn joined(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        if !kept.forgotten_since(known, at) {
            kept.guests
                .entry(guest.clone())
                .or_insert_with(|| known.clone());
        }

        Ok(())
    }

    async fn consents_to_mentions(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        consents: bool,
        at: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        if kept.forgotten_since(known, at) {
            return Ok(());
        }
        if kept
            .consents
            .get(known)
            .is_none_or(|(_, told_at, told_version)| (*told_at, *told_version) < (at, version))
        {
            kept.consents.insert(known.clone(), (consents, at, version));
        }

        Ok(())
    }

    async fn left(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        if kept.guests.get(guest) == Some(known) {
            kept.guests.remove(guest);
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        kept.consents.remove(known);
        kept.guests.retain(|_, joined_as| joined_as != known);
        let laid = kept.tombstones.entry(known.clone()).or_insert(at);
        *laid = (*laid).max(at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        let oldest: BTreeMap<(OffsetDateTime, String), KnownProjectGuestLink> = kept
            .tombstones
            .iter()
            .filter(|(_, laid)| **laid < before)
            .map(|(known, laid)| ((*laid, known.to_string()), known.clone()))
            .collect();
        let let_go: Vec<KnownProjectGuestLink> = oldest
            .into_values()
            .take(usize::try_from(at_most).unwrap_or(usize::MAX))
            .collect();
        for known in &let_go {
            kept.tombstones.remove(known);
        }

        Ok(u64::try_from(let_go.len()).unwrap_or(u64::MAX))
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
                    .and_then(|known| kept.consents.get(known))
                    .is_some_and(|(consents, _, _)| *consents)
            })
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryKnownProjectGuestCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownProjectGuestCatalog;

        async fn setup() -> Self {
            Self(
                InMemoryKnownProjectGuestCatalog::new(),
                InMemoryTransactions::new(),
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::known_project_guests_suite::known_project_guests_conformance_tests!(InMemory);
}
