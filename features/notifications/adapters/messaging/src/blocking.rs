use async_trait::async_trait;
use blocks_contract::{
    BLOCKED, BlockEventDTO, BlockedByDTO, BlockedFromDTO, BlockedSubjectDTO, FORGOTTEN, LIFTED,
};
use eventsourcing::{AccountId, Version};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{
    AddressDigest, Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, HearsBlocks,
    NotificationsCore,
};
use transactions::Transaction;

/// Keeps a copy of the blocks, so that nothing a project invites someone to, or shares with them,
/// reaches whoever blocks it; settled by each block's newest version,
/// and a block forgotten is not kept again by what is heard of it late.
pub struct RememberBlocksListener {
    notifications: NotificationsCore,
}

impl RememberBlocksListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for RememberBlocksListener {
    const NAME: &'static str = "notifications-remember-blocks";
    const LISTENS_TO: &'static [&'static str] = &[BLOCKED, LIFTED, FORGOTTEN];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<BlockEventDTO>(message)?;
        let id = BlockLink::from(told.aggregate.id.as_str());
        let version = Version::of(told.aggregate.version);

        match told.event.body {
            BlockEventDTO::Blocked { by, subject, from } => {
                self.notifications
                    .remember_blocked(
                        Some(transaction),
                        &id,
                        &Block {
                            by: crate::blocking::blocked_by(by),
                            subject: crate::blocking::subject(subject),
                            from: crate::blocking::from(from),
                        },
                        version,
                    )
                    .await?;
            }
            BlockEventDTO::Lifted => {
                self.notifications
                    .remember_lifted(Some(transaction), &id, version)
                    .await?;
            }
            BlockEventDTO::Forgotten => {
                self.notifications
                    .forget_block(Some(transaction), &id, message.occurred_at)
                    .await?;
            }
        }

        Ok(())
    }
}

fn blocked_by(by: BlockedByDTO) -> BlockedBy {
    match by {
        BlockedByDTO::Account(account) => BlockedBy::Account(AccountId::from(account)),
        BlockedByDTO::Address(digest) => BlockedBy::Address(AddressDigest::kept(digest)),
    }
}

fn subject(subject: BlockedSubjectDTO) -> BlockedSubject {
    match subject {
        BlockedSubjectDTO::Project(project) => BlockedSubject::Project(project),
        BlockedSubjectDTO::Instance => BlockedSubject::Instance,
    }
}

fn from(from: BlockedFromDTO) -> BlockedFrom {
    match from {
        BlockedFromDTO::Inviting => BlockedFrom::Inviting,
        BlockedFromDTO::Mailing => BlockedFrom::Mailing,
    }
}

#[cfg(test)]
mod tests {
    use notifications_core::{InMemoryKnownProjects, ProjectParts};
    use std::sync::Arc;

    use clock::FixedClock;
    use eventsourcing::InMemoryEventStore;
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{Listener, RoutingKey};
    use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
    use notifications_core::{AccountParts, AddressKey, InMemoryAccountPeople, KnownBlocks};
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use tombstones::InMemoryTombstones;
    use transactions::InMemoryTransactions;

    use super::*;

    use notifications_core::NotificationStores;

    struct Bench {
        blocks: Arc<InMemoryKnownBlocks>,
        listener: Inboxed<RememberBlocksListener>,
    }

    fn a_workbench() -> Bench {
        let tombstones = InMemoryTombstones::new();
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let transactions = Arc::new(InMemoryTransactions::new());
        let blocks = Arc::new(InMemoryKnownBlocks::new(tombstones.clone()));
        let notifications = NotificationsCore::new(
            NotificationStores {
                notice_store: Arc::new(InMemoryEventStore::new()),
                settings_store: Arc::new(InMemoryEventStore::new()),
                transactions: transactions.clone(),
                catalog: Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
                accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(
                    tombstones.clone(),
                ))),
                projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(
                    tombstones.clone(),
                ))),
                tombstones: Arc::new(tombstones.clone()),
            },
            blocks.clone(),
            clock.clone(),
            AddressKey::drawn(),
        );

        Bench {
            blocks,
            listener: Inboxed::new(
                RememberBlocksListener::new(notifications),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
        }
    }

    fn told(routing: &str, version: u64, event: Value) -> Message {
        Message::opening(
            RoutingKey::parse(routing).expect("a key is fine"),
            json!({
                "event": event,
                "aggregate": { "id": "block_1", "kind": "block", "version": version },
                "agent": { "kind": "account", "id": "account_ada" },
                "occurred_at": "1970-01-01T00:00:00Z",
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn the_loom_blocked_by(by: Value, version: u64) -> Message {
        crate::blocking::tests::told(
            BLOCKED,
            version,
            json!({
                "version": 1,
                "name": "BLOCKED",
                "by": by,
                "subject": { "kind": "project", "id": "project_loom" },
                "from": "inviting",
            }),
        )
    }

    fn by_ada() -> Value {
        json!({ "kind": "account", "id": "account_ada" })
    }

    fn adas_block() -> Block {
        Block {
            by: BlockedBy::Account(AccountId::from("account_ada")),
            subject: BlockedSubject::Project("project_loom".to_owned()),
            from: BlockedFrom::Inviting,
        }
    }

    async fn heard(bench: &Bench, message: &Message) {
        bench
            .listener
            .handle(message)
            .await
            .expect("the block is taken in");
    }

    async fn is_blocked(bench: &Bench, block: &Block) -> bool {
        bench
            .blocks
            .is_blocked(None, block)
            .await
            .expect("asking should succeed")
    }

    #[tokio::test]
    async fn a_block_heard_is_kept_and_a_lift_heard_after_it_lets_the_project_in_again() {
        // given: ada's block of the loom heard
        let bench = a_workbench();
        heard(&bench, &the_loom_blocked_by(by_ada(), 1)).await;

        // then: it is active
        assert!(is_blocked(&bench, &adas_block()).await);

        // when: its lift is heard
        heard(
            &bench,
            &told(LIFTED, 2, json!({ "version": 1, "name": "LIFTED" })),
        )
        .await;

        // then: it is not
        assert!(!is_blocked(&bench, &adas_block()).await);
    }

    #[tokio::test]
    async fn a_block_forgotten_is_not_kept_again_when_heard_of_late() {
        // given: ada's block heard, then forgotten
        let bench = a_workbench();
        heard(&bench, &the_loom_blocked_by(by_ada(), 1)).await;
        heard(
            &bench,
            &told(FORGOTTEN, 3, json!({ "version": 1, "name": "FORGOTTEN" })),
        )
        .await;

        // when: the block is heard again, made anew
        heard(&bench, &the_loom_blocked_by(by_ada(), 2)).await;

        // then: it is not active
        assert!(!is_blocked(&bench, &adas_block()).await);
    }

    #[tokio::test]
    async fn a_block_by_an_address_is_kept_by_its_digest() {
        // given: a block of the loom heard, by an address's digest
        let bench = a_workbench();
        heard(
            &bench,
            &the_loom_blocked_by(json!({ "kind": "address", "id": "digest_lena" }), 1),
        )
        .await;

        // then: the address's block is active, by that digest
        assert!(
            is_blocked(
                &bench,
                &Block {
                    by: BlockedBy::Address(AddressDigest::kept("digest_lena".to_owned())),
                    ..adas_block()
                }
            )
            .await
        );
    }

    #[test]
    fn the_listener_hears_every_block_event() {
        // expect: it hears a block made, lifted and forgotten
        for key in [BLOCKED, LIFTED, FORGOTTEN] {
            assert!(
                a_workbench()
                    .listener
                    .hears(&RoutingKey::parse(key).expect("a key is fine")),
                "{key}"
            );
        }
    }
}
