use guests_core::{CatalogError, Subject};

/// Subjects as one column: each as its kind and its id, joined by a colon, and set apart by spaces.
pub fn to_subjects_column(subjects: &[Subject]) -> String {
    subjects
        .iter()
        .map(|subject| {
            let (kind, id) = crate::kept::subjects::to_subject_columns(subject);
            format!("{kind}:{id}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Subjects read back from their column.
pub fn to_subjects(column: &str) -> Result<Vec<Subject>, CatalogError> {
    column
        .split_whitespace()
        .map(|kept| {
            let (kind, id) = kept
                .split_once(':')
                .ok_or_else(|| crate::kept::unreadable(format!("{kept:?} is no subject")))?;
            crate::kept::subjects::to_subject(kind, id)
        })
        .collect()
}
