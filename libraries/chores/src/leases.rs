use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;

/// What came of trying to take a lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lease {
    /// The lease is now held until the moment asked for.
    Taken,
    /// Someone else holds the lease until the moment given.
    HeldUntil(OffsetDateTime),
}

/// The leases of the chores whose work is kept in one database.
/// A lease is held until a moment and handed to whoever asks once that moment has passed,
/// so every instance asks the same table and only one of them does a chore's work.
/// A lease runs out on its own, so an instance that stops never keeps one for good.
#[async_trait]
pub trait ChoreLeases: Send + Sync {
    /// Takes the lease of that name until `until`, unless it is held past `now`.
    async fn take(
        &self,
        lease: &str,
        now: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Lease, ChoreLeasesError>;

    /// Hands back the lease of that name, whether it is still held or has run out.
    /// Tells whether there was one to hand back.
    async fn hand_back(&self, lease: &str) -> Result<bool, ChoreLeasesError>;
}

#[derive(Debug, Error)]
pub enum ChoreLeasesError {
    #[error("the chore leases could not be reached: {0}")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl ChoreLeasesError {
    /// The chore leases could not be reached, for the reason given.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}
