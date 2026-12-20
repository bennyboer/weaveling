//! How the databases keep what the catalogs hold, in each table's own form.
//! One file for each table that holds such a form; what more than one table writes lies here.

pub(crate) mod names;
pub(crate) mod summaries;
pub(crate) mod usage;
pub(crate) mod uses;

use assets_core::CatalogError;

pub(crate) const PROJECT: &str = "project";
pub(crate) const ACCOUNT: &str = "account";
pub(crate) const INSTANCE: &str = "instance";

/// A size or a version as the tables keep it, in a signed 64-bit column.
pub(crate) fn to_size_column(size: u64) -> Result<i64, CatalogError> {
    i64::try_from(size).map_err(CatalogError::backend)
}

fn unreadable(why: String) -> CatalogError {
    CatalogError::Backend(why.into())
}
