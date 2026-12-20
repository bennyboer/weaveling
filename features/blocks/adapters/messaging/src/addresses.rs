use accounts_contract::{AccountEventDTO, SIGNED_UP, SIGNED_UP_BY_INVITATION};
use async_trait::async_trait;
use blocks_core::{
    AddressDigest, AddressKey, BlockedFrom, BlockedSubject, BlocksCore, ProjectLink,
};
use email::EmailAddress;
use eventsourcing::AccountId;
use guests_contract::{GuestInvitationEventDTO, INVITING_AGAIN_PREVENTED};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

/// Keeps a project from inviting an address, as heard that the address asked so, by its digest alone.
pub struct BlockProjectsForAddressesListener {
    blocks: BlocksCore,
}

impl BlockProjectsForAddressesListener {
    pub fn new(blocks: BlocksCore) -> Self {
        Self { blocks }
    }
}

#[async_trait]
impl KeptHandler for BlockProjectsForAddressesListener {
    const NAME: &'static str = "blocks-block-projects-for-addresses";
    const LISTENS_TO: &'static [&'static str] = &[INVITING_AGAIN_PREVENTED];
    const WHEN_REFUSED: &'static str = "An address asked a project not to invite it again, and the blocks feature did not hear it. The project may invite that address again.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestInvitationEventDTO>(message)?;
        let GuestInvitationEventDTO::InvitingAgainPrevented {
            project,
            address_digest,
        } = told.event.body
        else {
            return Err(
                "this tells of no address preventing a project from inviting it again".into(),
            );
        };

        Ok(self
            .blocks
            .block_for_address(
                Some(transaction),
                &AddressDigest::kept(address_digest),
                BlockedSubject::Project(ProjectLink::from(project)),
                BlockedFrom::Inviting,
            )
            .await?)
    }
}

/// Remembers an account's address, by its digest, as the account is heard to sign up with it,
/// so what the address blocks from then on is the account's; what it blocked before becomes the account's too.
pub struct RememberAccountAddressesListener {
    blocks: BlocksCore,
    address_key: AddressKey,
}

impl RememberAccountAddressesListener {
    pub fn new(blocks: BlocksCore, address_key: AddressKey) -> Self {
        Self {
            blocks,
            address_key,
        }
    }
}

#[async_trait]
impl KeptHandler for RememberAccountAddressesListener {
    const NAME: &'static str = "blocks-remember-account-addresses";
    const LISTENS_TO: &'static [&'static str] = &[SIGNED_UP, SIGNED_UP_BY_INVITATION];
    const WHEN_REFUSED: &'static str = "An account signed up, and the blocks feature did not learn its address. What its address blocked stays the address's, still keeping its projects out, but the account does not find it under Blocked.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let (AccountEventDTO::SignedUp { personal }
        | AccountEventDTO::SignedUpByInvitation { personal }) = told.event.body
        else {
            return Err("this tells no account signed up".into());
        };
        let address = EmailAddress::new(&personal.email)?;

        Ok(self
            .blocks
            .remember_account_address(
                Some(transaction),
                &AccountId::from(told.aggregate.id),
                &AddressDigest::of(&address, &self.address_key),
            )
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blocks_catalog::{InMemoryBlockCatalog, InMemoryKnownAccounts, InMemoryKnownProjects};
    use blocks_core::ListedSubject;
    use clock::FixedClock;
    use eventsourcing::{Agent, InMemoryEventStore, Version};
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{Listener, RoutingKey};
    use registry::InMemoryRegistry;
    use serde_json::{Value, json};
    use throttling::InMemoryThrottles;
    use time::OffsetDateTime;
    use transacting::InMemoryTransactions;

    use super::*;

    use blocks_core::{BlockStores, Guards, Remembered};

    struct Wired {
        blocks: BlocksCore,
        address_key: AddressKey,
        blocked_for_address: Inboxed<BlockProjectsForAddressesListener>,
        handed: Inboxed<RememberAccountAddressesListener>,
    }

    /// Blocks knowing the loom, and not the shed.
    async fn a_workbench() -> Wired {
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let transactions = Arc::new(InMemoryTransactions::new());
        let address_key = AddressKey::drawn();
        let blocks = BlocksCore::new(
            BlockStores {
                store: Arc::new(InMemoryEventStore::new()),
                transactions: transactions.clone(),
                registry: Arc::new(InMemoryRegistry::new()),
                catalog: Arc::new(InMemoryBlockCatalog::new()),
            },
            Remembered {
                projects: Arc::new(InMemoryKnownProjects::new()),
                accounts: Arc::new(InMemoryKnownAccounts::new()),
            },
            Guards {
                throttles: Arc::new(InMemoryThrottles::default()),
                address_key: address_key.clone(),
            },
            clock.clone(),
        );
        blocks
            .remember_project_name(
                None,
                &ProjectLink::from("project_loom"),
                Version::of(1),
                "The Loom",
            )
            .await
            .expect("the loom is remembered");

        Wired {
            blocked_for_address: Inboxed::new(
                BlockProjectsForAddressesListener::new(blocks.clone()),
                transactions.clone(),
                Arc::new(InMemoryInbox::new(clock.clone())),
            ),
            handed: Inboxed::new(
                RememberAccountAddressesListener::new(blocks.clone(), address_key.clone()),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            blocks,
            address_key,
        }
    }

    fn told(routing: &str, kind: &str, id: &str, event: Value) -> Message {
        Message::opening(
            RoutingKey::parse(routing).expect("a key is fine"),
            json!({
                "event": event,
                "aggregate": { "id": id, "kind": kind, "version": 1 },
                "agent": { "kind": "system" },
                "occurred_at": "1970-01-01T00:00:00Z",
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn lenas_digest(wired: &Wired) -> AddressDigest {
        AddressDigest::of(
            &EmailAddress::new("lena@example.org").expect("an address is fine"),
            &wired.address_key,
        )
    }

    fn prevented_by_lena(wired: &Wired, project: &str) -> Message {
        crate::addresses::tests::told(
            INVITING_AGAIN_PREVENTED,
            "guest-invitation",
            "guest_invitation_1",
            json!({
                "version": 1,
                "name": "INVITING_AGAIN_PREVENTED",
                "project": project,
                "address_digest": crate::addresses::tests::lenas_digest(wired).as_str(),
            }),
        )
    }

    fn signed_up(key: &str, name: &str, account: &str, address: &str) -> Message {
        crate::addresses::tests::told(
            key,
            "account",
            account,
            json!({
                "version": 1,
                "name": name,
                "personal": { "name": "Lena", "email": address },
            }),
        )
    }

    fn the_loom() -> ListedSubject {
        ListedSubject::Project {
            id: ProjectLink::from("project_loom"),
            name: Some("The Loom".to_owned()),
        }
    }

    async fn blocked_by(wired: &Wired, account: &str) -> Vec<ListedSubject> {
        wired
            .blocks
            .blocks_of(&Agent::Account(AccountId::from(account)))
            .await
            .expect("listing should succeed")
            .into_iter()
            .map(|block| block.subject)
            .collect()
    }

    #[tokio::test]
    async fn an_address_blocking_a_known_project_becomes_the_accounts_block_once_it_signs_up() {
        // given: lena's address preventing the loom from inviting it again, as heard twice
        let wired = a_workbench().await;
        for _ in 0..2 {
            wired
                .blocked_for_address
                .handle(&prevented_by_lena(&wired, "project_loom"))
                .await
                .expect("the block is taken in");
        }

        // when: lena signs up with that address
        wired
            .handed
            .handle(&signed_up(
                SIGNED_UP,
                "SIGNED_UP",
                "account_lena",
                "Lena@Example.org",
            ))
            .await
            .expect("the sign-up is taken in");

        // then: her account finds the loom blocked, once
        assert_eq!(
            blocked_by(&wired, "account_lena").await,
            [crate::addresses::tests::the_loom()]
        );
    }

    #[tokio::test]
    async fn an_address_preventing_a_project_not_known_from_inviting_it_blocks_nothing() {
        // given: lena's address preventing the shed from inviting it again, the shed not known
        let wired = a_workbench().await;
        wired
            .blocked_for_address
            .handle(&prevented_by_lena(&wired, "project_shed"))
            .await
            .expect("the block is taken in");

        // when: lena signs up by invitation with that address
        wired
            .handed
            .handle(&signed_up(
                SIGNED_UP_BY_INVITATION,
                "SIGNED_UP_BY_INVITATION",
                "account_lena",
                "lena@example.org",
            ))
            .await
            .expect("the sign-up is taken in");

        // then: her account finds nothing blocked
        assert_eq!(blocked_by(&wired, "account_lena").await, []);
    }

    #[tokio::test]
    async fn an_account_signing_up_with_another_address_takes_over_no_block() {
        // given: lena's address preventing the loom from inviting it again
        let wired = a_workbench().await;
        wired
            .blocked_for_address
            .handle(&prevented_by_lena(&wired, "project_loom"))
            .await
            .expect("the block is taken in");

        // when: bo signs up with his own address
        wired
            .handed
            .handle(&signed_up(
                SIGNED_UP,
                "SIGNED_UP",
                "account_bo",
                "bo@example.org",
            ))
            .await
            .expect("the sign-up is taken in");

        // then: his account finds nothing blocked
        assert_eq!(blocked_by(&wired, "account_bo").await, []);
    }

    #[tokio::test]
    async fn the_listeners_hear_inviting_again_prevented_and_accounts_signed_up() {
        // expect: each hears its keys
        let hears = |listener: &dyn Listener, key: &str| {
            listener.hears(&RoutingKey::parse(key).expect("a key is fine"))
        };
        let wired = a_workbench().await;
        assert!(hears(&wired.blocked_for_address, INVITING_AGAIN_PREVENTED));
        for key in [SIGNED_UP, SIGNED_UP_BY_INVITATION] {
            assert!(hears(&wired.handed, key), "{key}");
        }
    }
}
