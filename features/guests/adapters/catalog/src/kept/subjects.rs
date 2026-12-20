use guests_core::{CatalogError, ReadingCopyLink, Subject};

const A_READING_COPY: &str = "reading_copy";

/// A subject as its two columns: its kind and its id.
pub fn to_subject_columns(subject: &Subject) -> (&'static str, &str) {
    match subject {
        Subject::ReadingCopy(copy) => (A_READING_COPY, copy.as_str()),
    }
}

/// A subject read back from its two columns.
pub fn to_subject(kind: &str, id: &str) -> Result<Subject, CatalogError> {
    match kind {
        A_READING_COPY => Ok(Subject::ReadingCopy(ReadingCopyLink::from(id))),
        other => Err(crate::kept::unreadable(format!(
            "{other:?} is no kind of subject"
        ))),
    }
}
