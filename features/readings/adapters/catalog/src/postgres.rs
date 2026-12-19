use sqlx::migrate::Migrator;
use time::OffsetDateTime;

/// The tables of every catalog in the crate.
pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}

/// A moment as the tables keep it, in microseconds since the epoch.
pub(crate) fn in_microseconds(at: OffsetDateTime) -> i64 {
    i64::try_from(at.unix_timestamp_nanos() / 1_000).expect("a moment fits a signed 64-bit column")
}
