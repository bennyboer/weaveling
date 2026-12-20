use std::str::FromStr;

use feedback_core::{CatalogError, FeedbackId, ReadingCopyLink, Subject};

use crate::kept::NoLongerReadable;

/// A subject as two columns keep it: its kind and its id, named as feedback is asked for by them.
pub(crate) fn to_columns(subject: &Subject) -> (String, String) {
    match subject {
        Subject::ReadingCopy(copy) => ("reading_copy".to_owned(), copy.to_string()),
        Subject::Feedback(piece) => ("feedback".to_owned(), piece.to_string()),
    }
}

/// A subject read back from its two columns.
pub(crate) fn read(kind: &str, id: &str) -> Result<Subject, CatalogError> {
    match kind {
        "reading_copy" => Ok(Subject::ReadingCopy(ReadingCopyLink::from(id))),
        "feedback" => FeedbackId::from_str(id)
            .map(Subject::Feedback)
            .map_err(|_| CatalogError::backend(NoLongerReadable("the piece feedback is given on"))),
        _ => Err(CatalogError::backend(NoLongerReadable(
            "what feedback is given on",
        ))),
    }
}
