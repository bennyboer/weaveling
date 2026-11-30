use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use guests_core::{
    CatalogError, GuestInvitationCatalog, GuestInvitationId, GuestInvitationSummary, KnownSubject,
    Subject, SubjectCatalog,
};
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

// TODO G2b: the same lists on PostgreSQL and SQLite, with a conformance suite every list runs.

/// The invitations to each subject, in memory, with a tombstone for each one forgotten.
#[derive(Default, Clone)]
pub struct InMemoryGuestInvitationCatalog {
    kept: Arc<Mutex<Invitations>>,
}

#[derive(Default, Clone)]
struct Invitations {
    listed: HashMap<GuestInvitationId, GuestInvitationSummary>,
    forgotten: HashMap<GuestInvitationId, OffsetDateTime>,
}

/// The subjects heard of, in memory, with a tombstone for each one gone.
#[derive(Default, Clone)]
pub struct InMemorySubjectCatalog {
    kept: Arc<Mutex<Subjects>>,
}

#[derive(Default, Clone)]
struct Subjects {
    known: HashMap<Subject, (KnownSubject, u64)>,
    gone: HashMap<Subject, OffsetDateTime>,
}

/// Takes out the tombstones laid before a time, the oldest first and no more than asked, answering how many.
fn oldest_forgotten<K: Clone + Ord + std::hash::Hash>(
    tombstones: &mut HashMap<K, OffsetDateTime>,
    before: OffsetDateTime,
    at_most: u64,
) -> u64 {
    let mut due: Vec<(OffsetDateTime, K)> = tombstones
        .iter()
        .filter(|(_, laid_at)| **laid_at < before)
        .map(|(key, laid_at)| (*laid_at, key.clone()))
        .collect();
    due.sort();
    due.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
    for (_, key) in &due {
        tombstones.remove(key);
    }

    u64::try_from(due.len()).unwrap_or(u64::MAX)
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

/// Puts back what a shared value held, should the transaction be rolled back.
fn undo_on_rollback<T: Clone + Send + Sync + 'static>(
    transaction: &mut Transaction,
    shared: &Arc<Mutex<T>>,
) -> Result<(), CatalogError> {
    let held = shared.lock().expect("a guests list lock poisoned").clone();
    let into = shared.clone();

    transacting::memory::undo_on_rollback(transaction, move || {
        *into.lock().expect("a guests list lock poisoned") = held;
    })
    .map_err(unreachable)
}

impl InMemoryGuestInvitationCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn held(&self) -> MutexGuard<'_, Invitations> {
        self.kept.lock().expect("a guests list lock poisoned")
    }
}

impl InMemorySubjectCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn held(&self) -> MutexGuard<'_, Subjects> {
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
        undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        if kept.forgotten.contains_key(&summary.id) {
            return Ok(());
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
        subject: &Subject,
    ) -> Result<Vec<GuestInvitationSummary>, CatalogError> {
        let mut on: Vec<GuestInvitationSummary> = self
            .held()
            .listed
            .values()
            .filter(|summary| summary.subject == *subject && summary.deleted_at.is_none())
            .cloned()
            .collect();
        on.sort_by_key(|summary| (!summary.works(), Reverse((summary.issued_at, summary.id))));

        Ok(on)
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
        undo_on_rollback(transaction, &self.kept)?;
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
        undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();

        Ok(oldest_forgotten(&mut kept.forgotten, before, at_most))
    }
}

#[async_trait]
impl SubjectCatalog for InMemorySubjectCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        known: &KnownSubject,
        version: u64,
    ) -> Result<(), CatalogError> {
        undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        if kept.gone.contains_key(subject) {
            return Ok(());
        }
        if kept
            .known
            .get(subject)
            .is_none_or(|(_, heard)| *heard < version)
        {
            kept.known.insert(subject.clone(), (known.clone(), version));
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        kept.known.remove(subject);
        kept.gone.entry(subject.clone()).or_insert(at);

        Ok(())
    }

    async fn known(&self, subject: &Subject) -> Result<Option<KnownSubject>, CatalogError> {
        Ok(self
            .held()
            .known
            .get(subject)
            .map(|(known, _)| known.clone()))
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();

        Ok(oldest_forgotten(&mut kept.gone, before, at_most))
    }

    async fn closed_before(&self, before: OffsetDateTime) -> Result<Vec<Subject>, CatalogError> {
        let mut closed: Vec<Subject> = self
            .held()
            .known
            .iter()
            .filter(|(_, (known, _))| known.open_until.is_some_and(|until| until < before))
            .map(|(subject, _)| subject.clone())
            .collect();
        closed.sort();

        Ok(closed)
    }
}
