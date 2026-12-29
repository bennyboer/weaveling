use std::collections::HashSet;

use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::ReadingCopiesError;

/// What a feature keeps of the reading copies, as it heard it from the readings, and how it is forgotten.
///
/// Each copy is one row, with the project it is of and a column per part: until when it is open, and its name.
/// Each part keeps the version of the copy it was heard at, so an older message heard late changes nothing.
/// A feature fills only the parts it reads; the others stay empty.
/// A deleted copy's row is forgotten, and a tombstone is laid for it.
/// So nothing heard of that copy later is kept again.
/// The tombstones are laid among the feature's own, of the kind `reading-copy`.
/// Personal data: `known_reading_copies` keeps the names writers gave their copies.
/// Cleaned up: each feature's listener of the readings forgets a copy once it is deleted.
/// Each feature's tombstones chore forgets the old tombstones later.
#[async_trait]
pub trait KnownReadingCopies: Send + Sync {
    /// Keeps until when a copy of a project is open as of a version of it, none if it is open with no end,
    /// unless a newer opening is kept already or the copy is forgotten.
    async fn remember_opening(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        project: &str,
        open_until: Option<OffsetDateTime>,
        version: Version,
    ) -> Result<(), ReadingCopiesError>;

    /// Keeps the name a copy of a project goes by as of a version of it,
    /// unless a newer one is kept already or the copy is forgotten.
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), ReadingCopiesError>;

    /// Forgets everything kept of a deleted copy, and lays a tombstone at the time it was deleted.
    /// A tombstone laid already keeps its time.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        at: OffsetDateTime,
    ) -> Result<(), ReadingCopiesError>;

    /// Those of the copies asked for that were deleted, while their tombstones are kept.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashSet<String>, ReadingCopiesError>;

    /// Whether a copy was deleted, while its tombstone is kept.
    async fn is_deleted(
        &self,
        within: Option<&mut Transaction>,
        copy: &str,
    ) -> Result<bool, ReadingCopiesError> {
        Ok(!self.deleted_among(within, &[copy]).await?.is_empty())
    }
}
