//! What the databases keep, each in the catalog's own form, apart from the core's,
//! so either can change without the other, and a form changes only together with a migration.
//! One file for each table that holds such a form. The subjects, the writers and the moments are kept
//! the same way in several tables, so each has a file of its own.
//! The snapshots of the stores kept in memory write what a piece is about and what it says in these forms too.

pub(crate) mod feedback;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
pub(crate) mod moments;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
pub(crate) mod subjects;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
pub(crate) mod writers;

/// Something the catalog keeps that no longer reads back as what it was.
#[derive(Debug)]
pub(crate) struct NoLongerReadable(pub &'static str);

impl std::fmt::Display for NoLongerReadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the catalog keeps {} that no longer reads back", self.0)
    }
}

impl std::error::Error for NoLongerReadable {}
