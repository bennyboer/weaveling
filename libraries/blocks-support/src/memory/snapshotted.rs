use email::AddressDigest;
use eventsourcing::{AccountId, Version};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryKnownBlocks, Kept, KeptBlock};
use crate::{Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject};

#[derive(Serialize, Deserialize)]
struct Written {
    link: String,
    block: Option<WrittenBlock>,
    active: bool,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenBlock {
    by: WrittenBy,
    subject: WrittenSubject,
    from: WrittenFrom,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WrittenBy {
    Account(String),
    Address(String),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WrittenSubject {
    Project(String),
    Instance,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WrittenFrom {
    Inviting,
    Mailing,
}

/// Every block known, with what it blocks once heard, whether it is active, and as of which version.
impl Snapshotted for InMemoryKnownBlocks {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .kept
            .read()
            .expect("kept blocks lock poisoned")
            .blocks
            .iter()
            .map(|(link, kept)| Written {
                link: link.as_str().to_owned(),
                block: kept.block.as_ref().map(written_block),
                active: kept.active,
                version: kept.version.count(),
            })
            .collect();
        written.sort_by(|one, other| one.link.cmp(&other.link));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let blocks = written
            .into_iter()
            .map(|each| {
                (
                    BlockLink::from(each.link.as_str()),
                    KeptBlock {
                        block: each.block.map(read_block),
                        active: each.active,
                        version: Version::of(each.version),
                    },
                )
            })
            .collect();
        *self.kept.write().expect("kept blocks lock poisoned") = Kept { blocks };

        Ok(())
    }
}

fn written_block(block: &Block) -> WrittenBlock {
    WrittenBlock {
        by: match &block.by {
            BlockedBy::Account(account) => WrittenBy::Account(account.as_str().to_owned()),
            BlockedBy::Address(digest) => WrittenBy::Address(digest.as_str().to_owned()),
        },
        subject: match &block.subject {
            BlockedSubject::Project(project) => WrittenSubject::Project(project.clone()),
            BlockedSubject::Instance => WrittenSubject::Instance,
        },
        from: match block.from {
            BlockedFrom::Inviting => WrittenFrom::Inviting,
            BlockedFrom::Mailing => WrittenFrom::Mailing,
        },
    }
}

fn read_block(written: WrittenBlock) -> Block {
    Block {
        by: match written.by {
            WrittenBy::Account(account) => BlockedBy::Account(AccountId::from(account)),
            WrittenBy::Address(digest) => BlockedBy::Address(AddressDigest::kept(digest)),
        },
        subject: match written.subject {
            WrittenSubject::Project(project) => BlockedSubject::Project(project),
            WrittenSubject::Instance => BlockedSubject::Instance,
        },
        from: match written.from {
            WrittenFrom::Inviting => BlockedFrom::Inviting,
            WrittenFrom::Mailing => BlockedFrom::Mailing,
        },
    }
}
