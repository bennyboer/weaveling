use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use guests_core::{CatalogError, KnownSubject, Subject, SubjectCatalog};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transacting::Transaction;

/// The subjects heard of, in memory, with a tombstone for each one gone among the feature's own.
#[derive(Clone)]
pub struct InMemorySubjectCatalog {
    kept: Arc<Mutex<Subjects>>,
    tombstones: InMemoryTombstones,
}

#[derive(Default, Clone)]
struct Subjects {
    known: HashMap<Subject, (KnownSubject, u64)>,
    names: HashMap<Subject, (String, u64)>,
}

impl InMemorySubjectCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            kept: Arc::default(),
            tombstones,
        }
    }

    fn held(&self) -> MutexGuard<'_, Subjects> {
        self.kept.lock().expect("a guests list lock poisoned")
    }

    async fn is_gone(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
    ) -> Result<bool, CatalogError> {
        let (kind, id) = crate::tombstone_kinds::of_subject(subject);

        self.tombstones
            .is_laid(Some(transaction), kind, id)
            .await
            .map_err(CatalogError::backend)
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
        if self.is_gone(transaction, subject).await? {
            return Ok(());
        }
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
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
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        {
            let mut kept = self.held();
            kept.known.remove(subject);
            kept.names.remove(subject);
        }
        let (kind, id) = crate::tombstone_kinds::of_subject(subject);

        self.tombstones
            .lay(transaction, kind, id, at)
            .await
            .map_err(CatalogError::backend)
    }

    async fn known(&self, subject: &Subject) -> Result<Option<KnownSubject>, CatalogError> {
        Ok(self
            .held()
            .known
            .get(subject)
            .map(|(known, _)| known.clone()))
    }

    async fn keep_name(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        if self.is_gone(transaction, subject).await? {
            return Ok(());
        }
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        if kept
            .names
            .get(subject)
            .is_none_or(|(_, heard)| *heard < version)
        {
            kept.names
                .insert(subject.clone(), (name.to_owned(), version));
        }

        Ok(())
    }

    async fn name_of(
        &self,
        _within: Option<&mut Transaction>,
        subject: &Subject,
    ) -> Result<Option<String>, CatalogError> {
        Ok(self.held().names.get(subject).map(|(name, _)| name.clone()))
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
