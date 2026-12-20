use blocks_contract::{BlockEventDTO, BlockedByDTO, BlockedFromDTO, BlockedSubjectDTO};
use blocks_core::{BlockEvent, BlockedBy, BlockedFrom, BlockedSubject};
use eventsourcing::Recorded;
use messaging::Message;

/// The message a block's event goes out as, its id and version in the envelope;
/// a snapshot goes out as none.
pub fn message_for(happened: &Recorded<BlockEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, to_event_dto)
}

fn to_event_dto(event: &BlockEvent) -> Option<BlockEventDTO> {
    Some(match event {
        BlockEvent::Blocked { by, subject, from } => BlockEventDTO::Blocked {
            by: crate::publishing::to_blocked_by_dto(by),
            subject: crate::publishing::to_blocked_subject_dto(subject),
            from: crate::publishing::to_blocked_from_dto(*from),
        },
        BlockEvent::Lifted => BlockEventDTO::Lifted,
        BlockEvent::Forgotten => BlockEventDTO::Forgotten,
        BlockEvent::Snapshotted { .. } => return None,
    })
}

fn to_blocked_by_dto(by: &BlockedBy) -> BlockedByDTO {
    match by {
        BlockedBy::Account(account) => BlockedByDTO::Account(account.as_str().to_owned()),
        BlockedBy::Address(digest) => BlockedByDTO::Address(digest.as_str().to_owned()),
    }
}

fn to_blocked_subject_dto(subject: &BlockedSubject) -> BlockedSubjectDTO {
    match subject {
        BlockedSubject::Project(project) => BlockedSubjectDTO::Project(project.as_str().to_owned()),
        BlockedSubject::Instance => BlockedSubjectDTO::Instance,
    }
}

fn to_blocked_from_dto(from: BlockedFrom) -> BlockedFromDTO {
    match from {
        BlockedFrom::Inviting => BlockedFromDTO::Inviting,
        BlockedFrom::Mailing => BlockedFromDTO::Mailing,
    }
}

#[cfg(test)]
mod tests {
    use blocks_core::{AddressDigest, BlockState, KIND, ProjectLink};
    use eventsourcing::{AccountId, Agent, AggregateContext, AggregateId, EventMetadata, Version};
    use time::OffsetDateTime;

    use super::*;

    fn recorded(event: BlockEvent, version: u64) -> Recorded<BlockEvent> {
        Recorded {
            event,
            metadata: EventMetadata {
                aggregate: AggregateId::from("block_1".to_owned()),
                kind: KIND,
                version: Version::of(version),
                occurred_at: OffsetDateTime::UNIX_EPOCH,
                agent: Agent::Account(AccountId::from("account_ada")),
                context: AggregateContext::default(),
                is_snapshot: false,
            },
        }
    }

    fn the_loom_blocked_by(by: BlockedBy) -> BlockEvent {
        BlockEvent::Blocked {
            by,
            subject: BlockedSubject::Project(ProjectLink::from("project_loom")),
            from: BlockedFrom::Inviting,
        }
    }

    #[test]
    fn a_block_made_is_published_with_who_blocks_what_from_what_its_id_and_version() {
        // given: ada blocking the loom from inviting her, again, at the block's third version
        let blocked = recorded(
            the_loom_blocked_by(BlockedBy::Account(AccountId::from("account_ada"))),
            3,
        );

        // when: it is published
        let message = message_for(&blocked).expect("a block made is published");

        // then: it lands on the blocked key, telling who blocks what from what
        assert_eq!(message.routing.to_string(), blocks_contract::BLOCKED);
        let told =
            eventpublishing::published_in::<BlockEventDTO>(&message).expect("the body reads back");
        assert_eq!(
            told.event.body,
            BlockEventDTO::Blocked {
                by: BlockedByDTO::Account("account_ada".to_owned()),
                subject: BlockedSubjectDTO::Project("project_loom".to_owned()),
                from: BlockedFromDTO::Inviting,
            }
        );
        // and: the block's id and version stand in the envelope
        assert_eq!(told.aggregate.id, "block_1");
        assert_eq!(told.aggregate.version, 3);
    }

    #[test]
    fn a_block_by_an_address_is_published_by_its_digest() {
        // given: an address blocking the loom, kept only as its digest
        let blocked = recorded(
            the_loom_blocked_by(BlockedBy::Address(AddressDigest::kept(
                "digest-of-lena".to_owned(),
            ))),
            1,
        );

        // when: it is published
        let message = message_for(&blocked).expect("a block made is published");

        // then: it tells the digest as who blocks
        assert_eq!(
            eventpublishing::published_in::<BlockEventDTO>(&message)
                .expect("the body reads back")
                .event
                .body,
            BlockEventDTO::Blocked {
                by: BlockedByDTO::Address("digest-of-lena".to_owned()),
                subject: BlockedSubjectDTO::Project("project_loom".to_owned()),
                from: BlockedFromDTO::Inviting,
            }
        );
    }

    #[test]
    fn a_block_lifted_or_forgotten_is_published_on_its_key_with_its_version() {
        // given: each of them
        for (event, key, body) in [
            (
                BlockEvent::Lifted,
                blocks_contract::LIFTED,
                BlockEventDTO::Lifted,
            ),
            (
                BlockEvent::Forgotten,
                blocks_contract::FORGOTTEN,
                BlockEventDTO::Forgotten,
            ),
        ] {
            // when: it is published
            let message = message_for(&recorded(event, 2)).expect("it is published");

            // then: it lands on its key, telling what happened, at the block's version
            assert_eq!(message.routing.to_string(), key);
            let told = eventpublishing::published_in::<BlockEventDTO>(&message)
                .expect("the body reads back");
            assert_eq!(told.event.body, body);
            assert_eq!(told.aggregate.version, 2);
        }
    }

    #[test]
    fn a_snapshot_is_not_published() {
        // given: a block's snapshot
        let snapshot = recorded(
            BlockEvent::Snapshotted {
                by: BlockedBy::Account(AccountId::from("account_ada")),
                subject: BlockedSubject::Project(ProjectLink::from("project_loom")),
                from: BlockedFrom::Inviting,
                state: BlockState::Active,
            },
            4,
        );

        // expect: it goes out as nothing
        assert!(message_for(&snapshot).is_none());
    }

    #[test]
    fn every_block_key_is_heard_by_the_key_for_every_block() {
        // given: the pattern for every block's event
        let every = messaging::Subscription::parse(blocks_contract::EVERY_BLOCK)
            .expect("a pattern is fine");

        // expect: it matches each key
        for key in [
            blocks_contract::BLOCKED,
            blocks_contract::LIFTED,
            blocks_contract::FORGOTTEN,
        ] {
            let routing = messaging::RoutingKey::parse(key).expect("a key is fine");
            assert!(every.covers(&routing), "{key}");
        }
    }
}
