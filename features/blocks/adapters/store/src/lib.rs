use blocks_core::{
    AddressDigest, BlockEvent, BlockState, BlockedBy, BlockedFrom, BlockedSubject, ProjectLink,
};
use eventsourcing::{AccountId, Codec};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
enum StoredBlockEvent {
    Blocked {
        by: StoredBlockedBy,
        subject: StoredBlockedSubject,
        from: StoredBlockedFrom,
    },
    Lifted,
    Forgotten,
    Snapshotted {
        by: StoredBlockedBy,
        subject: StoredBlockedSubject,
        from: StoredBlockedFrom,
        state: StoredBlockState,
    },
}

#[derive(Serialize, Deserialize)]
enum StoredBlockedBy {
    Account(String),
    Address(String),
}

#[derive(Serialize, Deserialize)]
enum StoredBlockedSubject {
    Project(String),
    Instance,
}

#[derive(Serialize, Deserialize)]
enum StoredBlockedFrom {
    Inviting,
    Mailing,
}

#[derive(Serialize, Deserialize)]
enum StoredBlockState {
    Active,
    Lifted,
    Forgotten,
}

pub fn codec() -> Codec<BlockEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredBlockEvent::from(event))
                .expect("a stored block event is plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredBlockEvent>(body)
                .ok()
                .map(BlockEvent::from)
        },
    }
}

impl From<&BlockedBy> for StoredBlockedBy {
    fn from(by: &BlockedBy) -> Self {
        match by {
            BlockedBy::Account(account) => Self::Account(account.as_str().to_owned()),
            BlockedBy::Address(digest) => Self::Address(digest.as_str().to_owned()),
        }
    }
}

impl From<StoredBlockedBy> for BlockedBy {
    fn from(stored: StoredBlockedBy) -> Self {
        match stored {
            StoredBlockedBy::Account(account) => Self::Account(AccountId::from(account)),
            StoredBlockedBy::Address(digest) => Self::Address(AddressDigest::kept(digest)),
        }
    }
}

impl From<&BlockedSubject> for StoredBlockedSubject {
    fn from(subject: &BlockedSubject) -> Self {
        match subject {
            BlockedSubject::Project(project) => Self::Project(project.as_str().to_owned()),
            BlockedSubject::Instance => Self::Instance,
        }
    }
}

impl From<StoredBlockedSubject> for BlockedSubject {
    fn from(stored: StoredBlockedSubject) -> Self {
        match stored {
            StoredBlockedSubject::Project(project) => Self::Project(ProjectLink::from(project)),
            StoredBlockedSubject::Instance => Self::Instance,
        }
    }
}

impl From<BlockedFrom> for StoredBlockedFrom {
    fn from(from: BlockedFrom) -> Self {
        match from {
            BlockedFrom::Inviting => Self::Inviting,
            BlockedFrom::Mailing => Self::Mailing,
        }
    }
}

impl From<StoredBlockedFrom> for BlockedFrom {
    fn from(stored: StoredBlockedFrom) -> Self {
        match stored {
            StoredBlockedFrom::Inviting => Self::Inviting,
            StoredBlockedFrom::Mailing => Self::Mailing,
        }
    }
}

impl From<BlockState> for StoredBlockState {
    fn from(state: BlockState) -> Self {
        match state {
            BlockState::Active => Self::Active,
            BlockState::Lifted => Self::Lifted,
            BlockState::Forgotten => Self::Forgotten,
        }
    }
}

impl From<StoredBlockState> for BlockState {
    fn from(stored: StoredBlockState) -> Self {
        match stored {
            StoredBlockState::Active => Self::Active,
            StoredBlockState::Lifted => Self::Lifted,
            StoredBlockState::Forgotten => Self::Forgotten,
        }
    }
}

impl From<&BlockEvent> for StoredBlockEvent {
    fn from(event: &BlockEvent) -> Self {
        match event {
            BlockEvent::Blocked { by, subject, from } => Self::Blocked {
                by: StoredBlockedBy::from(by),
                subject: StoredBlockedSubject::from(subject),
                from: StoredBlockedFrom::from(*from),
            },
            BlockEvent::Lifted => Self::Lifted,
            BlockEvent::Forgotten => Self::Forgotten,
            BlockEvent::Snapshotted {
                by,
                subject,
                from,
                state,
            } => Self::Snapshotted {
                by: StoredBlockedBy::from(by),
                subject: StoredBlockedSubject::from(subject),
                from: StoredBlockedFrom::from(*from),
                state: StoredBlockState::from(*state),
            },
        }
    }
}

impl From<StoredBlockEvent> for BlockEvent {
    fn from(stored: StoredBlockEvent) -> Self {
        match stored {
            StoredBlockEvent::Blocked { by, subject, from } => Self::Blocked {
                by: BlockedBy::from(by),
                subject: BlockedSubject::from(subject),
                from: BlockedFrom::from(from),
            },
            StoredBlockEvent::Lifted => Self::Lifted,
            StoredBlockEvent::Forgotten => Self::Forgotten,
            StoredBlockEvent::Snapshotted {
                by,
                subject,
                from,
                state,
            } => Self::Snapshotted {
                by: BlockedBy::from(by),
                subject: BlockedSubject::from(subject),
                from: BlockedFrom::from(from),
                state: BlockState::from(state),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn round_trip(event: BlockEvent) -> BlockEvent {
        let codec = codec();

        (codec.event)((codec.body)(&event)).expect("what we just wrote should be readable")
    }

    fn ada() -> BlockedBy {
        BlockedBy::Account(AccountId::from("account_ada"))
    }

    fn the_loom() -> BlockedSubject {
        BlockedSubject::Project(ProjectLink::from("project_loom"))
    }

    #[test]
    fn every_event_survives_the_journey_through_the_column() {
        // given: every kind of event, by an account and by an address, in every state
        let by_address = BlockedBy::Address(AddressDigest::kept("digest_lena".to_owned()));
        let mut events = vec![
            BlockEvent::Blocked {
                by: ada(),
                subject: the_loom(),
                from: BlockedFrom::Inviting,
            },
            BlockEvent::Blocked {
                by: by_address.clone(),
                subject: the_loom(),
                from: BlockedFrom::Inviting,
            },
            BlockEvent::Blocked {
                by: by_address,
                subject: BlockedSubject::Instance,
                from: BlockedFrom::Mailing,
            },
            BlockEvent::Lifted,
            BlockEvent::Forgotten,
        ];
        for state in [
            BlockState::Active,
            BlockState::Lifted,
            BlockState::Forgotten,
        ] {
            events.push(BlockEvent::Snapshotted {
                by: ada(),
                subject: the_loom(),
                from: BlockedFrom::Inviting,
                state,
            });
        }

        // then: each reads back as it was written
        for event in events {
            assert_eq!(round_trip(event.clone()), event);
        }
    }

    #[test]
    fn a_body_written_in_a_shape_we_no_longer_know_reads_as_nothing() {
        // given: a body in a shape no event has
        let nonsense = json!({ "WrittenByAHandFromAnotherAge": { "runes": 3 } });

        // then: it reads as no event
        assert!(((codec().event)(nonsense)).is_none());
    }

    #[test]
    fn the_stored_shape_names_its_variants() {
        // when: a block is written
        let written = (codec().body)(&BlockEvent::Blocked {
            by: ada(),
            subject: the_loom(),
            from: BlockedFrom::Inviting,
        });

        // then: its stored shape names each variant, and the ids as they are
        assert_eq!(
            written,
            json!({
                "Blocked": {
                    "by": { "Account": "account_ada" },
                    "subject": { "Project": "project_loom" },
                    "from": "Inviting",
                }
            })
        );
    }
}
