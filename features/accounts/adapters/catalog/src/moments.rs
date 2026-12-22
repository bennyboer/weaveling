use accounts_core::CatalogError;
use time::OffsetDateTime;

/// The moment a column keeps as microseconds since the Unix epoch.
pub fn read(column: &str, stored: i64) -> Result<OffsetDateTime, CatalogError> {
    clock::from_microseconds(stored).ok_or_else(|| {
        CatalogError::Backend(format!("{column} holds {stored}, which is no time").into())
    })
}

/// The moment a column keeps, if it keeps one.
pub fn read_if_any(
    column: &str,
    stored: Option<i64>,
) -> Result<Option<OffsetDateTime>, CatalogError> {
    stored
        .map(|stored| crate::moments::read(column, stored))
        .transpose()
}
