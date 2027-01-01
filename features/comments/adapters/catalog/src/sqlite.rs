use sqlx::migrate::Migrator;

/// The comments feature's tables on SQLite: the comments, the closed copies whose drafts were dropped, and the givers' names.
pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/sqlite")
}
