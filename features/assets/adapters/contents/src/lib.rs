#[cfg(served)]
mod folder;
mod memory;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;

#[cfg(served)]
pub use folder::FolderContents;
pub use memory::InMemoryContents;

#[cfg(feature = "postgres")]
pub use postgres::PostgresContents;
