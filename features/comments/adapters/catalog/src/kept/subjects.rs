use std::str::FromStr;

use comments_core::{CatalogError, CommentId, ProjectLink, ReadingCopyLink, Subject};

use crate::kept::NoLongerReadable;

/// A subject as two columns keep it: its kind and its id, named as comments are asked for by them.
pub(crate) fn to_columns(subject: &Subject) -> (String, String) {
    match subject {
        Subject::ReadingCopy(copy) => ("reading_copy".to_owned(), copy.to_string()),
        Subject::Comment(piece) => ("comment".to_owned(), piece.to_string()),
        Subject::LiveWork(project) => ("live_work".to_owned(), project.to_string()),
    }
}

/// A subject read back from its two columns.
pub(crate) fn read(kind: &str, id: &str) -> Result<Subject, CatalogError> {
    match kind {
        "reading_copy" => Ok(Subject::ReadingCopy(ReadingCopyLink::from(id))),
        "live_work" => Ok(Subject::LiveWork(ProjectLink::from(id))),
        "comment" => CommentId::from_str(id).map(Subject::Comment).map_err(|_| {
            CatalogError::backend(NoLongerReadable("the piece comments are given on"))
        }),
        _ => Err(CatalogError::backend(NoLongerReadable(
            "what comments are given on",
        ))),
    }
}
