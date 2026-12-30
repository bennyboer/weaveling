mod copy;
mod error;
mod hearing;
mod keeping;
mod memory;
mod parts;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use copy::{CopyRebuilders, OWNER, ProjectCopy, RESTATEMENT, RebuiltCopy};
pub use error::ProjectsError;
pub use hearing::{HearsProjects, KeepsProjects};
pub use keeping::KnownProjects;
pub use memory::InMemoryKnownProjects;
pub use parts::{ProjectNames, ProjectTrash};

/// The kind of the tombstone laid for a deleted project, among a feature's own tombstones.
pub const TOMBSTONE_KIND: &str = "project";

#[cfg(feature = "postgres")]
pub use postgres::PostgresKnownProjects;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteKnownProjects;
