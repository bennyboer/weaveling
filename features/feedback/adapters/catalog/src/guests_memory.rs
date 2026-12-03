use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::GuestId;
use feedback_core::{CatalogError, GuestCatalog, JoinedGuest, Subject};
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

#[derive(Debug, Clone)]
struct Kept {
    subject: Option<Subject>,
    name: String,
    version: u64,
}

#[derive(Debug, Clone, Default)]
struct Guests {
    kept: HashMap<GuestId, Kept>,
    tombstones: HashMap<Subject, OffsetDateTime>,
}

/// The guests who joined a subject, in memory.
#[derive(Debug, Default)]
pub struct InMemoryGuestCatalog {
    guests: Arc<RwLock<Guests>>,
}

impl InMemoryGuestCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Guests> {
        self.guests.read().expect("guest catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Guests> {
        self.guests.write().expect("guest catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let guests = self.read().clone();
        let into_guests = self.guests.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into_guests.write().expect("guest catalog lock poisoned") = guests;
        })
        .map_err(unreachable)
    }
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

#[async_trait]
impl GuestCatalog for InMemoryGuestCatalog {
    async fn joined(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        joined: &JoinedGuest,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut guests = self.write();
        if guests.tombstones.contains_key(&joined.subject) {
            return Ok(());
        }
        let kept = guests.kept.entry(guest.clone()).or_insert_with(|| Kept {
            subject: None,
            name: joined.name.clone(),
            version,
        });
        if kept.subject.is_none() {
            kept.subject = Some(joined.subject.clone());
        }
        if kept.version < version {
            kept.name = joined.name.clone();
            kept.version = version;
        }

        Ok(())
    }

    async fn renamed(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut guests = self.write();
        let kept = guests.kept.entry(guest.clone()).or_insert_with(|| Kept {
            subject: None,
            name: name.to_owned(),
            version,
        });
        if kept.version < version {
            kept.name = name.to_owned();
            kept.version = version;
        }

        Ok(())
    }

    async fn subject_gone(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut guests = self.write();
        guests
            .kept
            .retain(|_, kept| kept.subject.as_ref() != Some(subject));
        guests.tombstones.entry(subject.clone()).or_insert(at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut guests = self.write();
        let mut old: Vec<(OffsetDateTime, String, Subject)> = guests
            .tombstones
            .iter()
            .filter(|(_, at)| **at < before)
            .map(|(subject, at)| (*at, format!("{subject:?}"), subject.clone()))
            .collect();
        old.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, _, subject) in &old {
            guests.tombstones.remove(subject);
        }

        Ok(old.len() as u64)
    }

    async fn guests(
        &self,
        guests: &[GuestId],
    ) -> Result<HashMap<GuestId, JoinedGuest>, CatalogError> {
        let kept = self.read();

        Ok(guests
            .iter()
            .filter_map(|guest| {
                let found = kept.kept.get(guest)?;
                let subject = found.subject.clone()?;

                Some((
                    guest.clone(),
                    JoinedGuest {
                        subject,
                        name: found.name.clone(),
                    },
                ))
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryGuestCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryGuestCatalog;

        async fn setup() -> Self {
            Self(InMemoryGuestCatalog::new(), InMemoryTransactions::new())
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::guests_suite::guests_conformance_tests!(InMemory);
}
