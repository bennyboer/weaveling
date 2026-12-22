use accounts_core::SecretsError;
use time::OffsetDateTime;

/// The moment a column keeps as microseconds since the Unix epoch.
pub fn read(column: &str, stored: i64) -> Result<OffsetDateTime, SecretsError> {
    clock::from_microseconds(stored).ok_or_else(|| {
        SecretsError::Backend(format!("{column} holds {stored}, which is no time").into())
    })
}
