use sqlx::migrate::Migrator;

/// The feedback feature's tables on PostgreSQL: the feedback, the closed copies whose drafts were dropped, and the givers' names.
pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}
