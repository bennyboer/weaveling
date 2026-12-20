use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use guests_core::CatalogError;
use time::OffsetDateTime;
use transacting::Transaction;

/// Takes out the tombstones laid before a time, the oldest first and no more than asked, answering how many.
pub(crate) fn oldest_forgotten<K: Clone + Eq + Hash>(
    tombstones: &mut HashMap<K, OffsetDateTime>,
    before: OffsetDateTime,
    at_most: u64,
) -> u64 {
    let mut due: Vec<(OffsetDateTime, K)> = tombstones
        .iter()
        .filter(|(_, laid_at)| **laid_at < before)
        .map(|(key, laid_at)| (*laid_at, key.clone()))
        .collect();
    due.sort_by_key(|(laid_at, _)| *laid_at);
    due.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
    for (_, key) in &due {
        tombstones.remove(key);
    }

    u64::try_from(due.len()).unwrap_or(u64::MAX)
}

/// Puts back what a shared value held, should the transaction be rolled back.
pub(crate) fn undo_on_rollback<T: Clone + Send + Sync + 'static>(
    transaction: &mut Transaction,
    shared: &Arc<Mutex<T>>,
) -> Result<(), CatalogError> {
    let held = shared.lock().expect("a guests list lock poisoned").clone();
    let into = shared.clone();

    transacting::memory::undo_on_rollback(transaction, move || {
        *into.lock().expect("a guests list lock poisoned") = held;
    })
    .map_err(CatalogError::backend)
}
