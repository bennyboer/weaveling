use blocks_core::{
    AddressDigest, BlockCatalog, BlockId, BlockSummary, BlockedBy, BlockedFrom, BlockedSubject,
    KnownAccounts, ProjectLink,
};
use eventsourcing::AccountId;
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transacting::{InMemoryTransactions, Transactions};

use super::{InMemoryBlockCatalog, InMemoryKnownAccounts};

#[tokio::test]
async fn the_blocks_put_back_are_active_or_lifted_as_they_were() {
    // given: an account blocking a project from inviting it, an address blocking all mail,
    // and a block lifted
    let catalog = InMemoryBlockCatalog::new();
    let by_ada = BlockSummary {
        id: BlockId::generate(clock::at(1_000)),
        by: BlockedBy::Account(AccountId::from("account_ada")),
        subject: BlockedSubject::Project(ProjectLink::from("project_1")),
        from: BlockedFrom::Inviting,
    };
    let by_address = BlockSummary {
        id: BlockId::generate(clock::at(2_000)),
        by: BlockedBy::Address(AddressDigest::kept("digest_of_grace".to_owned())),
        subject: BlockedSubject::Instance,
        from: BlockedFrom::Mailing,
    };
    let lifted = BlockId::generate(clock::at(3_000));
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&by_ada, &by_address] {
        catalog
            .remember(&mut transaction, summary)
            .await
            .expect("remembering should succeed");
    }
    catalog
        .remember_lifted(&mut transaction, &lifted, clock::at(4_000))
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryBlockCatalog::new();
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: each block is active as it was
    for summary in [by_ada, by_address] {
        assert_eq!(
            begun_anew
                .of(None, &summary.by)
                .await
                .expect("listing should succeed"),
            vec![summary]
        );
    }
    // and: the lifted one is lifted since then
    assert_eq!(
        begun_anew
            .lifted_before(clock::at(5_000), 10)
            .await
            .expect("listing should succeed"),
        vec![lifted]
    );
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn a_block_without_an_id_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryBlockCatalog::new();

    // when: a block with an id that is none is put back
    let put_back = catalog.put_back(json!({
        "active": [{
            "id": "nothing",
            "by": { "Account": "account_ada" },
            "subject": "Instance",
            "from": "Mailing"
        }],
        "lifted": []
    }));

    // then: it is refused
    assert!(put_back.is_err());
}

#[tokio::test]
async fn the_accounts_put_back_are_known_at_their_addresses() {
    // given: an account known at its address
    let accounts = InMemoryKnownAccounts::new(InMemoryTombstones::new());
    let address = AddressDigest::kept("digest_of_ada".to_owned());
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    accounts
        .remember(&mut transaction, &AccountId::from("account_ada"), &address)
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into accounts begun anew
    let begun_anew = InMemoryKnownAccounts::new(InMemoryTombstones::new());
    begun_anew
        .put_back(accounts.held())
        .expect("the accounts read back what they wrote");

    // then: the account is known at its address
    assert_eq!(
        begun_anew
            .account_at(None, &address)
            .await
            .expect("finding should succeed"),
        Some(AccountId::from("account_ada"))
    );
    assert_eq!(begun_anew.held(), accounts.held());
}

#[test]
fn what_is_not_a_list_of_accounts_is_unreadable() {
    // given: accounts
    let accounts = InMemoryKnownAccounts::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = accounts.put_back(json!({ "known": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
