mod guests_memory;
mod invitations_memory;
mod known_memory;
mod memory;
mod pending_memory;
mod project_names_memory;
mod sessions_memory;
mod subjects_memory;

#[cfg(test)]
mod guests_suite;
#[cfg(test)]
mod invitations_suite;
#[cfg(test)]
mod known_suite;
#[cfg(test)]
mod memory_tests;
#[cfg(test)]
mod pending_suite;
#[cfg(test)]
mod project_names_suite;
#[cfg(test)]
mod sessions_suite;
#[cfg(test)]
mod subjects_suite;
#[cfg(test)]
mod suite;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod kept;

#[cfg(feature = "postgres")]
mod guests_postgres;
#[cfg(feature = "postgres")]
mod invitations_postgres;
#[cfg(feature = "postgres")]
mod known_postgres;
#[cfg(feature = "postgres")]
mod pending_postgres;
#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;
#[cfg(feature = "postgres")]
mod project_names_postgres;
#[cfg(feature = "postgres")]
mod sessions_postgres;
#[cfg(feature = "postgres")]
mod subjects_postgres;

#[cfg(feature = "sqlite")]
mod guests_sqlite;
#[cfg(feature = "sqlite")]
mod invitations_sqlite;
#[cfg(feature = "sqlite")]
mod known_sqlite;
#[cfg(feature = "sqlite")]
mod pending_sqlite;
#[cfg(feature = "sqlite")]
mod project_names_sqlite;
#[cfg(feature = "sqlite")]
mod sessions_sqlite;
#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;
#[cfg(feature = "sqlite")]
mod subjects_sqlite;

pub use blocks_support::InMemoryKnownBlocks;
pub use guests_memory::InMemoryGuestCatalog;
pub use invitations_memory::InMemoryGuestInvitationCatalog;
pub use known_memory::InMemoryKnownProjectGuestCatalog;
pub use pending_memory::InMemoryPendingGuestInvitations;
pub use project_names_memory::InMemoryProjectNameCatalog;
pub use sessions_memory::InMemoryGuestSessions;
pub use subjects_memory::InMemorySubjectCatalog;

#[cfg(feature = "postgres")]
pub use blocks_support::PostgresKnownBlocks;
#[cfg(feature = "postgres")]
pub use guests_postgres::PostgresGuestCatalog;
#[cfg(feature = "postgres")]
pub use invitations_postgres::PostgresGuestInvitationCatalog;
#[cfg(feature = "postgres")]
pub use known_postgres::PostgresKnownProjectGuestCatalog;
#[cfg(feature = "postgres")]
pub use pending_postgres::PostgresPendingGuestInvitations;
#[cfg(feature = "postgres")]
pub use project_names_postgres::PostgresProjectNameCatalog;
#[cfg(feature = "postgres")]
pub use sessions_postgres::PostgresGuestSessions;
#[cfg(feature = "postgres")]
pub use subjects_postgres::PostgresSubjectCatalog;

#[cfg(feature = "sqlite")]
pub use blocks_support::SqliteKnownBlocks;
#[cfg(feature = "sqlite")]
pub use guests_sqlite::SqliteGuestCatalog;
#[cfg(feature = "sqlite")]
pub use invitations_sqlite::SqliteGuestInvitationCatalog;
#[cfg(feature = "sqlite")]
pub use known_sqlite::SqliteKnownProjectGuestCatalog;
#[cfg(feature = "sqlite")]
pub use pending_sqlite::SqlitePendingGuestInvitations;
#[cfg(feature = "sqlite")]
pub use project_names_sqlite::SqliteProjectNameCatalog;
#[cfg(feature = "sqlite")]
pub use sessions_sqlite::SqliteGuestSessions;
#[cfg(feature = "sqlite")]
pub use subjects_sqlite::SqliteSubjectCatalog;
