use blocks_core::{
    AddressDigest, BlockSummary, BlockedBy, BlockedFrom, BlockedSubject, CatalogError, ProjectLink,
};
use eventsourcing::AccountId;

const ACCOUNT: &str = "account";
const ADDRESS: &str = "address";
const PROJECT: &str = "project";
const INSTANCE: &str = "instance";
const INVITING: &str = "inviting";
const MAILING: &str = "mailing";

/// Who blocks, as the kind and id the columns keep.
pub(crate) fn blocker(by: &BlockedBy) -> (&'static str, String) {
    match by {
        BlockedBy::Account(account) => (ACCOUNT, account.as_str().to_owned()),
        BlockedBy::Address(digest) => (ADDRESS, digest.as_str().to_owned()),
    }
}

/// What is blocked, as the kind and id the columns keep.
pub(crate) fn subject(subject: &BlockedSubject) -> (&'static str, String) {
    match subject {
        BlockedSubject::Project(project) => (PROJECT, project.as_str().to_owned()),
        BlockedSubject::Instance => (INSTANCE, String::new()),
    }
}

/// What it is blocked from, as the column keeps it.
pub(crate) fn from(from: BlockedFrom) -> &'static str {
    match from {
        BlockedFrom::Inviting => INVITING,
        BlockedFrom::Mailing => MAILING,
    }
}

/// The columns of one row, read back as the block they keep.
pub(crate) struct Row {
    pub(crate) block: String,
    pub(crate) blocker_kind: String,
    pub(crate) blocker: String,
    pub(crate) subject_kind: String,
    pub(crate) subject: String,
    pub(crate) blocked_from: String,
}

impl Row {
    pub(crate) fn summary(self) -> Result<BlockSummary, CatalogError> {
        let by = match self.blocker_kind.as_str() {
            ACCOUNT => BlockedBy::Account(AccountId::from(self.blocker)),
            ADDRESS => BlockedBy::Address(AddressDigest::kept(self.blocker)),
            unknown => return Err(crate::columns::unreadable("blocker", unknown)),
        };
        let subject = match self.subject_kind.as_str() {
            PROJECT => BlockedSubject::Project(ProjectLink::from(self.subject)),
            INSTANCE => BlockedSubject::Instance,
            unknown => return Err(crate::columns::unreadable("subject", unknown)),
        };
        let from = match self.blocked_from.as_str() {
            INVITING => BlockedFrom::Inviting,
            MAILING => BlockedFrom::Mailing,
            unknown => return Err(crate::columns::unreadable("purpose", unknown)),
        };

        Ok(BlockSummary {
            id: self
                .block
                .parse()
                .map_err(|failure| CatalogError::Backend(Box::new(failure)))?,
            by,
            subject,
            from,
        })
    }
}

pub(crate) fn unreadable(what: &str, kind: &str) -> CatalogError {
    CatalogError::Backend(format!("a block keeps a {what} of no known kind: {kind}").into())
}
