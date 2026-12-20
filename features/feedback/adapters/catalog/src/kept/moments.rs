use feedback_core::CatalogError;
use time::OffsetDateTime;

/// A moment as the tables keep it, in microseconds since the epoch.
pub(crate) fn to_column(at: OffsetDateTime) -> i64 {
    i64::try_from(at.unix_timestamp_nanos() / 1_000).expect("a moment fits a signed 64-bit column")
}

/// A moment read back from its microseconds.
pub(crate) fn read(micros: i64) -> Result<OffsetDateTime, CatalogError> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(micros) * 1_000)
        .map_err(CatalogError::backend)
}
