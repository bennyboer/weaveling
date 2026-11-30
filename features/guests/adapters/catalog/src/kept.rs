use std::error::Error;

use guests_core::{CatalogError, ReadingCopyLink, Subject};

const A_READING_COPY: &str = "reading_copy";

pub fn unreachable(failure: impl Error + Send + Sync + 'static) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

pub fn unreadable(what: String) -> CatalogError {
    CatalogError::Backend(what.into())
}

/// A subject as its two columns: its kind and its id.
pub fn subject_columns(subject: &Subject) -> (&'static str, &str) {
    match subject {
        Subject::ReadingCopy(copy) => (A_READING_COPY, copy.as_str()),
    }
}

/// A subject read back from its two columns.
pub fn subject_read(kind: &str, id: &str) -> Result<Subject, CatalogError> {
    match kind {
        A_READING_COPY => Ok(Subject::ReadingCopy(ReadingCopyLink::from(id))),
        other => Err(unreadable(format!("{other:?} is no kind of subject"))),
    }
}

/// A count kept in an `INTEGER` column.
pub fn counted(stored: i32) -> Result<u32, CatalogError> {
    u32::try_from(stored).map_err(unreachable)
}

/// A count to keep in an `INTEGER` column.
pub fn stored(count: u32) -> Result<i32, CatalogError> {
    i32::try_from(count).map_err(unreachable)
}
