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

/// A moment read back from the microseconds a column keeps.
pub(crate) fn to_moment(microseconds: i64) -> Result<time::OffsetDateTime, CatalogError> {
    clock::from_microseconds(microseconds)
        .ok_or_else(|| unreadable(format!("no moment is {microseconds}")))
}
