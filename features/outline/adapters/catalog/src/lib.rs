use outline_core::Attachment;

mod memory;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod rows;
pub mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;

#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;

pub use memory::InMemoryOutlineCatalog;

/// The kind of the tombstone laid for an outline that was discarded.
pub const OUTLINE_TOMBSTONE_KIND: &str = "outline";

/// The kind of the tombstone laid for what an outline held once it went, which is the kind of what it is.
pub fn tombstone_kind_of(attachment: &Attachment) -> &'static str {
    match attachment {
        Attachment::Scene(_) => "scene",
        Attachment::Idea(_) => "idea",
    }
}

#[cfg(feature = "postgres")]
pub use postgres::PostgresOutlineCatalog;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteOutlineCatalog;
