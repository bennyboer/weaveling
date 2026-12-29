use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use eventsourcing::Agent;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::{Transaction, memory};

use crate::{GuestAccessError, KnownGuestAccess, Subject, kept_as};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Default)]
struct Kept {
    /// Who was let in or out where, by the subject, the kind of guest and their id:
    /// the version of the guest that told it, and whether they are let in.
    words: BTreeMap<(Subject, &'static str, String), (u64, bool)>,
    /// The guests forgotten on a subject, by the subject, the kind of guest and their id, and when.
    forgotten: HashMap<(Subject, &'static str, String), OffsetDateTime>,
}

/// Who was let in to which subject, in memory.
#[derive(Debug)]
pub struct InMemoryGuestAccess {
    kept: Arc<Mutex<Kept>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryGuestAccess {
    /// Keeps who was let in where in memory, and lays the tombstones of subjects gone among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            kept: Arc::default(),
            tombstones,
        }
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
    /// Keeps whether a guest is let in to a subject, as of a version of the guest told at a time, unless a newer
    /// word is kept, the subject is gone, or the word was told before the guest was forgotten there.
    async fn told(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
        let_in: bool,
    ) -> Result<(), GuestAccessError> {
        let (kind, id) = kept_as(guest).ok_or(GuestAccessError::NoGuest)?;
        self.undo_on_rollback(transaction)?;
        if self
            .tombstones
            .is_laid(None, &crate::tombstone_kind(subject), &subject.id)
            .await
            .map_err(|failure| GuestAccessError::Backend(Box::new(failure)))?
        {
            return Ok(());
        }
        let mut kept = self.kept();
        let key = (subject.clone(), kind, id);
        if kept
            .forgotten
            .get(&key)
            .is_some_and(|forgotten_at| told_at < *forgotten_at)
        {
            return Ok(());
        }
        let word = kept.words.entry(key).or_insert((0, false));
        if word.0 < version {
            *word = (version, let_in);
        }

        Ok(())
    }
}

#[async_trait]
impl KnownGuestAccess for InMemoryGuestAccess {
    async fn let_in(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), GuestAccessError> {
        self.told(transaction, guest, subject, version, told_at, true)
            .await
    }

    async fn shut_out(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), GuestAccessError> {
        self.told(transaction, guest, subject, version, told_at, false)
            .await
    }

    async fn forget_guest(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), GuestAccessError> {
        let (kind, id) = kept_as(guest).ok_or(GuestAccessError::NoGuest)?;
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        let key = (subject.clone(), kind, id);
        kept.words.remove(&key);
        let laid_at = kept.forgotten.entry(key).or_insert(at);
        *laid_at = (*laid_at).max(at);

        Ok(())
    }

    async fn subject_gone(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), GuestAccessError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(
                transaction,
                &crate::tombstone_kind(subject),
                &subject.id,
                at,
            )
            .await
            .map_err(|failure| GuestAccessError::Backend(Box::new(failure)))?;
        self.kept().words.retain(|(on, _, _), _| on != subject);

        Ok(())
    }

    async fn forget_guest_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, GuestAccessError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.kept();
        let mut old: Vec<(OffsetDateTime, (Subject, &'static str, String))> = kept
            .forgotten
            .iter()
            .filter(|(_, laid_at)| **laid_at < before)
            .map(|(key, laid_at)| (*laid_at, key.clone()))
            .collect();
        old.sort();
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, key) in &old {
            kept.forgotten.remove(key);
        }

        Ok(u64::try_from(old.len()).unwrap_or(u64::MAX))
    }

    async fn lets_in(
        &self,
        _within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
    ) -> Result<bool, GuestAccessError> {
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
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(
        InMemoryGuestAccess,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryGuestAccess;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryGuestAccess::new(tombstones.clone()),
                tombstones,
                InMemoryTransactions::new(),
            )
        }

        fn store(&self) -> &Self::Store {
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

    crate::conformance_tests!(InMemory);
}
