use crate::{BlockedBy, BlockedFrom, BlockedSubject};

const ACCOUNT: &str = "account";
const ADDRESS: &str = "address";
const PROJECT: &str = "project";
const INSTANCE: &str = "instance";
const INVITING: &str = "inviting";
const MAILING: &str = "mailing";

/// Who blocks, as the kind and id the columns keep.
pub(crate) fn to_blocker_columns(by: &BlockedBy) -> (&'static str, &str) {
    match by {
        BlockedBy::Account(account) => (ACCOUNT, account.as_str()),
        BlockedBy::Address(digest) => (ADDRESS, digest.as_str()),
    }
}

/// What is blocked, as the kind and id the columns keep.
pub(crate) fn to_subject_columns(subject: &BlockedSubject) -> (&'static str, &str) {
    match subject {
        BlockedSubject::Project(project) => (PROJECT, project.as_str()),
        BlockedSubject::Instance => (INSTANCE, ""),
    }
}

/// What it is blocked from, as the column keeps it.
pub(crate) fn to_from_column(from: BlockedFrom) -> &'static str {
    match from {
        BlockedFrom::Inviting => INVITING,
        BlockedFrom::Mailing => MAILING,
    }
}
