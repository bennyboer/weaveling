//! What the databases keep, each in the catalog's own form, apart from the core's,
//! so either can change without the other, and a form changes only together with a migration.

pub(crate) mod outcome;
pub(crate) mod scope;
