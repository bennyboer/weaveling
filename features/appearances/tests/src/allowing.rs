use std::sync::Arc;

use access::{AccessAuthorizer, InMemoryAccess};
use appearances_core::{AppearanceCatalog, AppearanceStores, AppearancesCore, Remembered};
use authorizing::AllowingEverything;
use clock::FixedClock;
use tombstones::InMemoryTombstones;
use transactions::Transactions;

/// Builds the core as it runs without accounts, where everyone may do everything.
/// This holds no matter what its own access records contain.
pub fn everyone(
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn AppearanceCatalog>,
    tombstones: InMemoryTombstones,
) -> AppearancesCore {
    AppearancesCore::new(
        AppearanceStores {
            transactions,
            catalog,
            tombstones: Arc::new(tombstones.clone()),
        },
        Remembered {
            projects: Arc::new(projects_support::InMemoryKnownProjects::new(tombstones)),
            access: AccessAuthorizer::new(Arc::new(InMemoryAccess::new())),
        },
        Arc::new(AllowingEverything),
        Arc::new(FixedClock::new(clock::at(1_700_000_000))),
    )
}
