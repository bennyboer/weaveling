use std::collections::HashMap;

use blocks_core::{
    AddressDigest, BlockId, BlockSummary, BlockedBy, BlockedFrom, BlockedSubject, ProjectLink,
};
use eventsourcing::AccountId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryBlockCatalog, InMemoryKnownAccounts};

#[derive(Serialize, Deserialize)]
struct WrittenBlocks {
    active: Vec<WrittenBlock>,
    lifted: Vec<WrittenLifted>,
}

#[derive(Serialize, Deserialize)]
struct WrittenBlock {
    id: String,
    by: WrittenBlocker,
    subject: WrittenSubject,
    from: WrittenFrom,
}

#[derive(Serialize, Deserialize)]
enum WrittenBlocker {
    Account(String),
    Address(String),
}

#[derive(Serialize, Deserialize)]
enum WrittenSubject {
    Project(String),
    Instance,
}

#[derive(Serialize, Deserialize)]
enum WrittenFrom {
    Inviting,
    Mailing,
}

#[derive(Serialize, Deserialize)]
struct WrittenLifted {
    block: String,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
struct WrittenAccount {
    account: String,
    address: String,
}

/// Every active block with who blocks what from what, and since when each lifted one is lifted.
impl Snapshotted for InMemoryBlockCatalog {
    fn held(&self) -> Value {
        let mut active: Vec<WrittenBlock> = self
            .active
            .read()
            .expect("block catalog lock poisoned")
            .iter()
            .map(WrittenBlock::from)
            .collect();
        active.sort_by(|one, other| one.id.cmp(&other.id));
        let mut lifted: Vec<WrittenLifted> = self
            .lifted
            .read()
            .expect("block catalog lock poisoned")
            .iter()
            .map(|(block, at)| WrittenLifted {
                block: block.to_string(),
                at: *at,
            })
            .collect();
        lifted.sort_by(|one, other| one.block.cmp(&other.block));

        snapshots::written(&WrittenBlocks { active, lifted })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: WrittenBlocks = snapshots::read(held)?;
        let active = written
            .active
            .into_iter()
            .map(BlockSummary::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let mut lifted = HashMap::new();
        for each in written.lifted {
            lifted.insert(crate::memory::snapshotted::block(&each.block)?, each.at);
        }
        *self.active.write().expect("block catalog lock poisoned") = active;
        *self.lifted.write().expect("block catalog lock poisoned") = lifted;

        Ok(())
    }
}

/// Every account known, with the digest of its address.
impl Snapshotted for InMemoryKnownAccounts {
    fn held(&self) -> Value {
        let mut written: Vec<WrittenAccount> = self
            .known
            .read()
            .expect("known accounts lock poisoned")
            .iter()
            .map(|(account, address)| WrittenAccount {
                account: account.to_string(),
                address: address.as_str().to_owned(),
            })
            .collect();
        written.sort_by(|one, other| one.account.cmp(&other.account));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<WrittenAccount> = snapshots::read(held)?;
        let known: HashMap<AccountId, AddressDigest> = written
            .into_iter()
            .map(|each| {
                (
                    AccountId::from(each.account),
                    AddressDigest::kept(each.address),
                )
            })
            .collect();
        *self.known.write().expect("known accounts lock poisoned") = known;

        Ok(())
    }
}

fn block(written: &str) -> Result<BlockId, Unreadable> {
    written.parse().map_err(|invalid| Unreadable {
        why: format!("{written:?} is no block: {invalid}"),
    })
}

impl From<&BlockSummary> for WrittenBlock {
    fn from(summary: &BlockSummary) -> Self {
        Self {
            id: summary.id.to_string(),
            by: match &summary.by {
                BlockedBy::Account(account) => WrittenBlocker::Account(account.to_string()),
                BlockedBy::Address(digest) => WrittenBlocker::Address(digest.as_str().to_owned()),
            },
            subject: match &summary.subject {
                BlockedSubject::Project(project) => {
                    WrittenSubject::Project(project.as_str().to_owned())
                }
                BlockedSubject::Instance => WrittenSubject::Instance,
            },
            from: match summary.from {
                BlockedFrom::Inviting => WrittenFrom::Inviting,
                BlockedFrom::Mailing => WrittenFrom::Mailing,
            },
        }
    }
}

impl TryFrom<WrittenBlock> for BlockSummary {
    type Error = Unreadable;

    fn try_from(written: WrittenBlock) -> Result<Self, Unreadable> {
        Ok(Self {
            id: crate::memory::snapshotted::block(&written.id)?,
            by: match written.by {
                WrittenBlocker::Account(account) => BlockedBy::Account(AccountId::from(account)),
                WrittenBlocker::Address(digest) => BlockedBy::Address(AddressDigest::kept(digest)),
            },
            subject: match written.subject {
                WrittenSubject::Project(project) => {
                    BlockedSubject::Project(ProjectLink::from(project))
                }
                WrittenSubject::Instance => BlockedSubject::Instance,
            },
            from: match written.from {
                WrittenFrom::Inviting => BlockedFrom::Inviting,
                WrittenFrom::Mailing => BlockedFrom::Mailing,
            },
        })
    }
}
