use email::AddressDigest;
use eventsourcing::{AccountId, Version};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryKnownBlocks;
use crate::{Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, KnownBlocks};

fn an_account_blocking_invitations_into(project: &str) -> Block {
    Block {
        by: BlockedBy::Account(AccountId::from("account_ada")),
        subject: BlockedSubject::Project(project.to_owned()),
        from: BlockedFrom::Inviting,
    }
}

fn an_address_blocking_mails_from_the_instance() -> Block {
    Block {
        by: BlockedBy::Address(AddressDigest::kept("00ff".to_owned())),
        subject: BlockedSubject::Instance,
        from: BlockedFrom::Mailing,
    }
}

#[tokio::test]
async fn the_blocks_put_back_block_as_they_did() {
    // given: two blocks heard, and a third heard and lifted
    let blocks = InMemoryKnownBlocks::new(InMemoryTombstones::new());
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    blocks
        .remember_blocked(
            &mut transaction,
            &BlockLink::from("block_1"),
            &an_account_blocking_invitations_into("project_1"),
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");
    blocks
        .remember_blocked(
            &mut transaction,
            &BlockLink::from("block_2"),
            &an_address_blocking_mails_from_the_instance(),
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");
    blocks
        .remember_blocked(
            &mut transaction,
            &BlockLink::from("block_3"),
            &an_account_blocking_invitations_into("project_3"),
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");
    blocks
        .remember_lifted(
            &mut transaction,
            &BlockLink::from("block_3"),
            Version::of(2),
        )
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into blocks begun anew
    let begun_anew = InMemoryKnownBlocks::new(InMemoryTombstones::new());
    begun_anew
        .put_back(blocks.held())
        .expect("the blocks read back what they wrote");

    // then: the two blocks still block
    assert!(
        begun_anew
            .is_blocked(None, &an_account_blocking_invitations_into("project_1"))
            .await
            .expect("reading should succeed")
    );
    assert!(
        begun_anew
            .is_blocked(None, &an_address_blocking_mails_from_the_instance())
            .await
            .expect("reading should succeed")
    );

    // and: the lifted one does not
    assert!(
        !begun_anew
            .is_blocked(None, &an_account_blocking_invitations_into("project_3"))
            .await
            .expect("reading should succeed")
    );
}

#[test]
fn what_is_not_a_list_of_blocks_is_unreadable() {
    // given: known blocks
    let blocks = InMemoryKnownBlocks::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = blocks.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}

#[test]
fn a_block_from_something_unknown_is_unreadable() {
    // given: known blocks
    let blocks = InMemoryKnownBlocks::new(InMemoryTombstones::new());

    // when: a block from something neither inviting nor mailing is put back
    let put_back = blocks.put_back(json!([{
        "link": "block_1",
        "block": { "by": { "account": "account_ada" }, "subject": "instance", "from": "calling" },
        "active": true,
        "version": 1
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
