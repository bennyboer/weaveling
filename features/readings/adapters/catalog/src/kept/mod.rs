//! What the databases keep, each in the catalog's own form, apart from the API's,
//! so either can change without the other, and a form changes only together with a migration.
//! One file for each table that holds such a form; the blocks are shared by the scenes' texts and the copies' contents.
//! The snapshots of the stores kept in memory write the blocks in this form too.

pub(crate) mod blocks;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
pub(crate) mod books;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
pub(crate) mod contents;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
pub(crate) mod copies;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
pub(crate) mod scene_texts;
