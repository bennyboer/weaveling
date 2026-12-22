mod feedback_memory;
#[cfg(test)]
mod feedback_suite;
mod guest_names_memory;
#[cfg(test)]
mod guest_names_suite;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod kept;
mod known_project_guests_memory;
#[cfg(test)]
mod known_project_guests_suite;
mod pending_drafts_memory;
#[cfg(test)]
mod pending_drafts_suite;
mod reading_copies_memory;
#[cfg(test)]
mod reading_copies_suite;
mod tombstone_kinds;
mod watches_memory;
#[cfg(test)]
mod watches_suite;
#[cfg(test)]
mod workbench;

#[cfg(feature = "postgres")]
mod feedback_postgres;
#[cfg(feature = "postgres")]
mod guest_names_postgres;
#[cfg(feature = "postgres")]
mod known_project_guests_postgres;
#[cfg(feature = "postgres")]
mod pending_drafts_postgres;
#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;
#[cfg(feature = "postgres")]
mod reading_copies_postgres;
#[cfg(feature = "postgres")]
mod watches_postgres;

#[cfg(feature = "sqlite")]
mod feedback_sqlite;
#[cfg(feature = "sqlite")]
mod guest_names_sqlite;
#[cfg(feature = "sqlite")]
mod known_project_guests_sqlite;
#[cfg(feature = "sqlite")]
mod pending_drafts_sqlite;
#[cfg(feature = "sqlite")]
mod reading_copies_sqlite;
#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;
#[cfg(feature = "sqlite")]
mod watches_sqlite;

pub use feedback_memory::InMemoryFeedbackCatalog;
pub use guest_names_memory::InMemoryKnownGuests;
pub use known_project_guests_memory::InMemoryKnownProjectGuests;
pub use pending_drafts_memory::InMemoryPendingDraftCatalog;
pub use reading_copies_memory::InMemoryKnownReadingCopies;
pub use watches_memory::InMemoryWatchCatalog;

#[cfg(feature = "postgres")]
pub use feedback_postgres::PostgresFeedbackCatalog;
#[cfg(feature = "postgres")]
pub use guest_names_postgres::PostgresKnownGuests;
#[cfg(feature = "postgres")]
pub use known_project_guests_postgres::PostgresKnownProjectGuests;
#[cfg(feature = "postgres")]
pub use pending_drafts_postgres::PostgresPendingDraftCatalog;
#[cfg(feature = "postgres")]
pub use reading_copies_postgres::PostgresKnownReadingCopies;
#[cfg(feature = "postgres")]
pub use watches_postgres::PostgresWatchCatalog;

#[cfg(feature = "sqlite")]
pub use feedback_sqlite::SqliteFeedbackCatalog;
#[cfg(feature = "sqlite")]
pub use guest_names_sqlite::SqliteKnownGuests;
#[cfg(feature = "sqlite")]
pub use known_project_guests_sqlite::SqliteKnownProjectGuests;
#[cfg(feature = "sqlite")]
pub use pending_drafts_sqlite::SqlitePendingDraftCatalog;
#[cfg(feature = "sqlite")]
pub use reading_copies_sqlite::SqliteKnownReadingCopies;
#[cfg(feature = "sqlite")]
pub use watches_sqlite::SqliteWatchCatalog;
