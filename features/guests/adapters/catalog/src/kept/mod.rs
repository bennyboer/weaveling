//! What the databases keep, each in the catalog's own columns, apart from the core's types,
//! so either can change without the other, and a column changes only together with a migration.
//! One file for each table whose columns need reading back; a subject's two columns are shared by several tables.

pub(crate) mod guest_invitations;
pub(crate) mod guests;
pub(crate) mod known_project_guests;
pub(crate) mod pending_guest_invitations;
pub(crate) mod subjects;

use guests_core::CatalogError;

/// A row the databases hold that does not read back as what it should be.
pub fn unreadable(what: String) -> CatalogError {
    CatalogError::Backend(what.into())
}
