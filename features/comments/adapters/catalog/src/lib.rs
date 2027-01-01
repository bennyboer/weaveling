mod comments_memory;
#[cfg(test)]
mod comments_suite;
mod drafts_dropped_memory;
#[cfg(test)]
mod drafts_dropped_suite;
mod guest_names_memory;
#[cfg(test)]
mod guest_names_suite;
mod kept;
mod known_project_guests_memory;
#[cfg(test)]
mod known_project_guests_suite;
mod outlines_memory;
#[cfg(test)]
mod outlines_suite;
mod outlines_written;
mod pending_drafts_memory;
#[cfg(test)]
mod pending_drafts_suite;
mod tombstone_kinds;
mod watches_memory;
#[cfg(test)]
mod watches_suite;
#[cfg(test)]
mod workbench;
mod written;

#[cfg(feature = "postgres")]
mod comments_postgres;
#[cfg(feature = "postgres")]
mod drafts_dropped_postgres;
#[cfg(feature = "postgres")]
mod guest_names_postgres;
#[cfg(feature = "postgres")]
mod known_project_guests_postgres;
#[cfg(feature = "postgres")]
mod outlines_postgres;
#[cfg(feature = "postgres")]
mod pending_drafts_postgres;
#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;
#[cfg(feature = "postgres")]
mod watches_postgres;

#[cfg(feature = "sqlite")]
mod comments_sqlite;
#[cfg(feature = "sqlite")]
mod drafts_dropped_sqlite;
#[cfg(feature = "sqlite")]
mod guest_names_sqlite;
#[cfg(feature = "sqlite")]
mod known_project_guests_sqlite;
#[cfg(feature = "sqlite")]
mod outlines_sqlite;
#[cfg(feature = "sqlite")]
mod pending_drafts_sqlite;
#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;
#[cfg(feature = "sqlite")]
mod watches_sqlite;

pub use comments_memory::InMemoryCommentCatalog;
pub use drafts_dropped_memory::InMemoryDraftsDropped;
pub use guest_names_memory::InMemoryKnownGuests;
pub use known_project_guests_memory::InMemoryKnownProjectGuests;
pub use outlines_memory::InMemoryKnownOutlines;
pub use pending_drafts_memory::InMemoryPendingDraftCatalog;
pub use watches_memory::InMemoryWatchCatalog;

#[cfg(feature = "postgres")]
pub use comments_postgres::PostgresCommentCatalog;
#[cfg(feature = "postgres")]
pub use drafts_dropped_postgres::PostgresDraftsDropped;
#[cfg(feature = "postgres")]
pub use guest_names_postgres::PostgresKnownGuests;
#[cfg(feature = "postgres")]
pub use known_project_guests_postgres::PostgresKnownProjectGuests;
#[cfg(feature = "postgres")]
pub use outlines_postgres::PostgresKnownOutlines;
#[cfg(feature = "postgres")]
pub use pending_drafts_postgres::PostgresPendingDraftCatalog;
#[cfg(feature = "postgres")]
pub use watches_postgres::PostgresWatchCatalog;

#[cfg(feature = "sqlite")]
pub use comments_sqlite::SqliteCommentCatalog;
#[cfg(feature = "sqlite")]
pub use drafts_dropped_sqlite::SqliteDraftsDropped;
#[cfg(feature = "sqlite")]
pub use guest_names_sqlite::SqliteKnownGuests;
#[cfg(feature = "sqlite")]
pub use known_project_guests_sqlite::SqliteKnownProjectGuests;
#[cfg(feature = "sqlite")]
pub use outlines_sqlite::SqliteKnownOutlines;
#[cfg(feature = "sqlite")]
pub use pending_drafts_sqlite::SqlitePendingDraftCatalog;
#[cfg(feature = "sqlite")]
pub use watches_sqlite::SqliteWatchCatalog;
