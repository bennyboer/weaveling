use clock::text;
use guests_core::CatalogError;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;

const LEDGER: &str = "_sqlx_migrations_guests";

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// A moment read back from the text a column keeps it as.
pub(crate) fn to_moment(written: String) -> Result<OffsetDateTime, CatalogError> {
    text::read(&written).ok_or_else(|| crate::kept::unreadable(format!("{written:?} is no moment")))
}

/// A moment that may be missing, read back from the text a column keeps it as.
pub(crate) fn to_optional_moment(
    written: Option<String>,
) -> Result<Option<OffsetDateTime>, CatalogError> {
    written.map(to_moment).transpose()
}
