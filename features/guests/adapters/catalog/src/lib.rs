mod guests_memory;
#[cfg(feature = "postgres")]
mod guests_postgres;
#[cfg(feature = "sqlite")]
mod guests_sqlite;
#[cfg(test)]
mod guests_suite;
mod known_memory;
#[cfg(feature = "postgres")]
mod known_postgres;
#[cfg(feature = "sqlite")]
mod known_sqlite;
#[cfg(test)]
mod known_suite;
mod mail_blocks_memory;
#[cfg(feature = "postgres")]
mod mail_blocks_postgres;
#[cfg(feature = "sqlite")]
mod mail_blocks_sqlite;
#[cfg(test)]
mod mail_blocks_suite;
mod memory;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod pending_columns;
mod pending_memory;
#[cfg(feature = "postgres")]
mod pending_postgres;
#[cfg(feature = "sqlite")]
mod pending_sqlite;
#[cfg(test)]
mod pending_suite;
mod project_names_memory;
#[cfg(feature = "postgres")]
mod project_names_postgres;
#[cfg(feature = "sqlite")]
mod project_names_sqlite;
#[cfg(test)]
mod project_names_suite;
mod sessions_memory;
#[cfg(feature = "postgres")]
mod sessions_postgres;
#[cfg(feature = "sqlite")]
mod sessions_sqlite;
#[cfg(test)]
mod sessions_suite;
pub mod suite;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod kept;

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;

#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;

#[cfg(test)]
mod memory_tests;

pub use guests_memory::InMemoryGuestCatalog;
pub use known_memory::InMemoryKnownProjectGuestCatalog;
pub use mail_blocks_memory::InMemoryMailBlocks;
pub use memory::{InMemoryGuestInvitationCatalog, InMemorySubjectCatalog};
pub use pending_memory::InMemoryPendingGuestInvitations;
pub use project_names_memory::InMemoryProjectNameCatalog;
pub use sessions_memory::InMemoryGuestSessions;

#[cfg(feature = "postgres")]
pub use guests_postgres::PostgresGuestCatalog;
#[cfg(feature = "sqlite")]
pub use guests_sqlite::SqliteGuestCatalog;
#[cfg(feature = "postgres")]
pub use known_postgres::PostgresKnownProjectGuestCatalog;
#[cfg(feature = "sqlite")]
pub use known_sqlite::SqliteKnownProjectGuestCatalog;
#[cfg(feature = "postgres")]
pub use mail_blocks_postgres::PostgresMailBlocks;
#[cfg(feature = "sqlite")]
pub use mail_blocks_sqlite::SqliteMailBlocks;
#[cfg(feature = "postgres")]
pub use pending_postgres::PostgresPendingGuestInvitations;
#[cfg(feature = "sqlite")]
pub use pending_sqlite::SqlitePendingGuestInvitations;
#[cfg(feature = "postgres")]
pub use postgres::{PostgresGuestInvitationCatalog, PostgresSubjectCatalog};
#[cfg(feature = "postgres")]
pub use project_names_postgres::PostgresProjectNameCatalog;
#[cfg(feature = "sqlite")]
pub use project_names_sqlite::SqliteProjectNameCatalog;
#[cfg(feature = "postgres")]
pub use sessions_postgres::PostgresGuestSessions;
#[cfg(feature = "sqlite")]
pub use sessions_sqlite::SqliteGuestSessions;
#[cfg(feature = "sqlite")]
pub use sqlite::{SqliteGuestInvitationCatalog, SqliteSubjectCatalog};
