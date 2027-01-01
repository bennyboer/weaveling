use sqlx::migrate::Migrator;

/// The comments feature's tables on PostgreSQL: the comments, the closed copies whose drafts were dropped, and the givers' names.
pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}
