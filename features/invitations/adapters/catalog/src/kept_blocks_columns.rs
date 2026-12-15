use std::error::Error;

use invitations_core::{BlockedBy, BlockedFrom, BlockedSubject, CatalogError};

const ACCOUNT: &str = "account";
const PROJECT: &str = "project";
const INVITING: &str = "inviting";

/// Who blocks, as the kind and id the columns keep.
pub(crate) fn blocker(by: &BlockedBy) -> (&'static str, &str) {
    match by {
        BlockedBy::Account(account) => (ACCOUNT, account.as_str()),
    }
}

/// What is blocked, as the kind and id the columns keep.
pub(crate) fn subject(subject: &BlockedSubject) -> (&'static str, &str) {
    match subject {
        BlockedSubject::Project(project) => (PROJECT, project.as_str()),
    }
}

/// What it is blocked from, as the column keeps it.
pub(crate) fn from(from: BlockedFrom) -> &'static str {
    match from {
        BlockedFrom::Inviting => INVITING,
    }
}

pub(crate) fn unreachable(failure: impl Error + Send + Sync + 'static) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}
