use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use eventsourcing::Agent;
use time::OffsetDateTime;
use transacting::{Transaction, memory};

use crate::{GuestAccessCatalog, GuestAccessError, Subject, kept_as};

#[derive(Debug, Clone, Default)]
struct Kept {
    /// Who was let in or out where, by the subject, the kind of guest and their id:
    /// the version of the guest that told it, and whether they are let in.
    words: BTreeMap<(Subject, &'static str, String), (u64, bool)>,
    /// The subjects gone, and when their tombstones were laid.
    gone: HashMap<Subject, OffsetDateTime>,
}

/// Who was let in to which subject, in memory.
#[derive(Debug, Default)]
pub struct InMemoryGuestAccess {
    kept: Arc<Mutex<Kept>>,
}

impl InMemoryGuestAccess {
    pub fn new() -> Self {
        Self::default()
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept
            .lock()
            .expect("who was let in where is not poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), GuestAccessError> {
        let before = self.kept().clone();
        let into = self.kept.clone();

        memory::undo_on_rollback(transaction, move || {
            *into.lock().expect("who was let in where is not poisoned") = before;
        })
        .map_err(|failure| GuestAccessError::Backend(Box::new(failure)))
    }
}

impl InMemoryGuestAccess {
    /// Keeps whether a guest is let in to a subject, as of a version of the guest, unless a newer word is kept
    /// or the subject is gone.
    fn told(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        let_in: bool,
    ) -> Result<(), GuestAccessError> {
        let (kind, id) = kept_as(guest).ok_or(GuestAccessError::NoGuest)?;
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        if kept.gone.contains_key(subject) {
            return Ok(());
        }
        let word = kept
            .words
            .entry((subject.clone(), kind, id))
            .or_insert((0, false));
        if word.0 < version {
            *word = (version, let_in);
        }

        Ok(())
    }
}

#[async_trait]
impl GuestAccessCatalog for InMemoryGuestAccess {
    async fn let_in(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
    ) -> Result<(), GuestAccessError> {
        self.told(transaction, guest, subject, version, true)
    }

    async fn shut_out(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
    ) -> Result<(), GuestAccessError> {
        self.told(transaction, guest, subject, version, false)
    }

    async fn subject_gone(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), GuestAccessError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        kept.words.retain(|(on, _, _), _| on != subject);
        kept.gone.entry(subject.clone()).or_insert(at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, GuestAccessError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        let mut old: Vec<(OffsetDateTime, Subject)> = kept
            .gone
            .iter()
            .filter(|(_, laid_at)| **laid_at < before)
            .map(|(subject, laid_at)| (*laid_at, subject.clone()))
            .collect();
        old.sort();
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, subject) in &old {
            kept.gone.remove(subject);
        }

        Ok(old.len() as u64)
    }

    async fn lets_in(&self, guest: &Agent, subject: &Subject) -> Result<bool, GuestAccessError> {
        let Some((kind, id)) = kept_as(guest) else {
            return Ok(false);
        };

        Ok(self
            .kept()
            .words
            .get(&(subject.clone(), kind, id))
            .is_some_and(|(_, let_in)| *let_in))
    }

    async fn subjects_of(&self, guest: &Agent) -> Result<Vec<Subject>, GuestAccessError> {
        let Some((kind, id)) = kept_as(guest) else {
            return Ok(vec![]);
        };

        Ok(self
            .kept()
            .words
            .iter()
            .filter(|((_, of_kind, of_id), (_, let_in))| {
                *of_kind == kind && *of_id == id && *let_in
            })
            .map(|((subject, _, _), _)| subject.clone())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryGuestAccess, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryGuestAccess;

        async fn setup() -> Self {
            Self(InMemoryGuestAccess::new(), InMemoryTransactions::new())
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
