use feedback_core::CatalogError;
use time::OffsetDateTime;

use super::NoLongerReadable;

/// A moment read back from the microseconds a table keeps.
pub(crate) fn read(microseconds: i64) -> Result<OffsetDateTime, CatalogError> {
    clock::from_microseconds(microseconds)
        .ok_or_else(|| CatalogError::backend(NoLongerReadable("a moment")))
}
