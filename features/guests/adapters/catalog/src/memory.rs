use std::sync::{Arc, Mutex};

use guests_core::CatalogError;
use transactions::Transaction;

/// Puts back what a shared value held, should the transaction be rolled back.
pub(crate) fn undo_on_rollback<T: Clone + Send + Sync + 'static>(
    transaction: &mut Transaction,
    shared: &Arc<Mutex<T>>,
) -> Result<(), CatalogError> {
    let held = shared.lock().expect("a guests list lock poisoned").clone();
    let into = shared.clone();

    transactions::memory::undo_on_rollback(transaction, move || {
        *into.lock().expect("a guests list lock poisoned") = held;
    })
    .map_err(CatalogError::backend)
}
