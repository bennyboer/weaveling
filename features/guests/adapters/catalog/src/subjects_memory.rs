use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use guests_core::{CatalogError, KnownSubject, Subject, SubjectCatalog};
use time::OffsetDateTime;
use transacting::Transaction;

/// The subjects heard of, in memory, with a tombstone for each one gone.
#[derive(Default, Clone)]
pub struct InMemorySubjectCatalog {
    kept: Arc<Mutex<Subjects>>,
}

#[derive(Default, Clone)]
struct Subjects {
    known: HashMap<Subject, (KnownSubject, u64)>,
    names: HashMap<Subject, (String, u64)>,
    gone: HashMap<Subject, OffsetDateTime>,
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
impl SubjectCatalog for InMemorySubjectCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        known: &KnownSubject,
        version: u64,
    ) -> Result<(), CatalogError> {
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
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
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        kept.known.remove(subject);
        kept.names.remove(subject);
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

    async fn keep_name(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();
        if kept.gone.contains_key(subject) {
            return Ok(());
        }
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

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        crate::memory::undo_on_rollback(transaction, &self.kept)?;
        let mut kept = self.held();

        Ok(crate::memory::oldest_forgotten(
            &mut kept.gone,
            before,
            at_most,
        ))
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
