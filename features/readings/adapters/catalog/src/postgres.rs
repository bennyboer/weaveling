use sqlx::migrate::Migrator;

/// The tables of every catalog in the crate.
pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}
