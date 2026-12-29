use std::sync::Arc;

use access::{AccessAuthorizer, InMemoryAccess};
use authorizing::AllowingEverything;
use clock::FixedClock;
use statistics_core::{StatisticsCore, StatisticsStores, WordCountCatalog};
use tombstones::Tombstones;
use transactions::Transactions;

/// Builds the core as it runs without accounts, where everyone may do everything.
/// This holds no matter what its own access records contain.
pub fn everyone(
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn WordCountCatalog>,
    tombstones: Arc<dyn Tombstones>,
) -> StatisticsCore {
    StatisticsCore::new(
        StatisticsStores {
            transactions,
            catalog,
            tombstones,
        },
        AccessAuthorizer::new(Arc::new(InMemoryAccess::new())),
        Arc::new(AllowingEverything),
        Arc::new(FixedClock::new(clock::at(1_700_000_000))),
    )
}
