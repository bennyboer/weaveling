mod memory;
pub mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;

#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;

pub use memory::InMemoryBoardCatalog;

/// The kind of the tombstone laid for a board that was discarded.
pub const BOARD_TOMBSTONE_KIND: &str = "board";

/// The kind of the tombstone laid for an idea that was discarded, as boards heard it.
pub const IDEA_TOMBSTONE_KIND: &str = "idea";

#[cfg(feature = "postgres")]
pub use postgres::PostgresBoardCatalog;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteBoardCatalog;
