use guest_access::InMemoryGuestAccess;
use std::sync::Arc;

use crate::sample::SampleBook;
use access::{InMemoryAccess, KeptAccess};
use authorizing::AllowingEverything;
use clock::FixedClock;
use eventsourcing::InMemoryEventStore;
use readings_catalog::{
    InMemoryAccountNameCatalog, InMemoryReadingCopyCatalog, InMemoryReadingCopyContents,
};
use readings_core::{NobodyFollows, ReadingsCore};
use transacting::InMemoryTransactions;

/// Builds the core as it runs without accounts, where everyone may do everything, around the sample book.
/// This holds no matter what its own access records contain.
pub fn everyone() -> ReadingsCore {
    ReadingsCore::new(
        Arc::new(SampleBook),
        Arc::new(SampleBook),
        Arc::new(InMemoryReadingCopyCatalog::new()),
        Arc::new(InMemoryAccountNameCatalog::new()),
        Arc::new(InMemoryGuestAccess::new()),
        Arc::new(InMemoryReadingCopyContents::new()),
        Arc::new(InMemoryEventStore::new()),
        Arc::new(NobodyFollows),
        Arc::new(InMemoryTransactions::new()),
        KeptAccess::new(Arc::new(InMemoryAccess::new())),
        Arc::new(AllowingEverything),
        Arc::new(FixedClock::new(clock::at(1_700_000_000))),
    )
}
