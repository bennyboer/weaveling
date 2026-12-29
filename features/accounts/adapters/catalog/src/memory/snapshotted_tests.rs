use std::collections::BTreeMap;

use accounts_core::{
    AccountCatalog, AccountId, AccountName, AccountSummary, DeletionAskedBy, EmailAddress,
    InProject, Lock, LockKind, LockReason, PendingDeletion,
};
use eventsourcing::Version;
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryAccountCatalog;

fn a_summary(id: AccountId, name: &str) -> AccountSummary {
    AccountSummary {
        id,
        version: Version::of(4),
        name: AccountName::new(name).expect("a fit name"),
        email: EmailAddress::new(&format!("{}@example.com", name.to_lowercase()))
            .expect("a valid address"),
        verified: true,
        operator: false,
        signed_up_at: clock::at(1_000),
        locks: BTreeMap::new(),
        second_factor: false,
        deletion: None,
    }
}

#[tokio::test]
async fn the_catalog_put_back_lists_the_accounts_and_projects_it_held() {
    // given: a locked account up for deletion, an account beside it, their shared project,
    // and a project disbanded
    let catalog = InMemoryAccountCatalog::new();
    let ada = AccountId::generate(clock::at(1_000));
    let bo = AccountId::generate(clock::at(2_000));
    let locked = AccountSummary {
        operator: true,
        second_factor: true,
        locks: BTreeMap::from([(
            LockKind::Operator,
            Lock {
                reason: LockReason::new("Spam").expect("a fit reason"),
                since: clock::at(3_000),
            },
        )]),
        deletion: Some(PendingDeletion {
            until: clock::at(9_000),
            asked_by: DeletionAskedBy::Operator,
        }),
        ..a_summary(ada, "Ada")
    };
    let beside = a_summary(bo, "Bo");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&locked, &beside] {
        catalog
            .remember(&mut transaction, summary)
            .await
            .expect("remembering should succeed");
    }
    for (account, held) in [(&ada, InProject::Owner), (&bo, InProject::Member)] {
        catalog
            .remember_holding(
                &mut transaction,
                "project_loom",
                account,
                Version::of(2),
                Some(held),
                clock::at(4_000),
            )
            .await
            .expect("remembering a holding should succeed");
    }
    catalog
        .remember_disbanded(
            &mut transaction,
            "project_weft",
            Version::of(7),
            clock::at(5_000),
        )
        .await
        .expect("remembering a disbanded project should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryAccountCatalog::new();
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the accounts are listed as they were
    assert_eq!(
        begun_anew
            .listed_after(None, 10)
            .await
            .expect("listing should succeed"),
        vec![beside, locked]
    );
    // and: the project they share is shared still, and its owner must hand it over
    assert_eq!(
        begun_anew
            .projects_shared(&ada, &bo)
            .await
            .expect("reading should succeed"),
        vec!["project_loom".to_owned()]
    );
    assert_eq!(
        begun_anew
            .projects_to_hand_over(&ada)
            .await
            .expect("reading should succeed"),
        vec!["project_loom".to_owned()]
    );
    // and: it holds the same as the catalog it was taken from
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn an_account_without_a_valid_address_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryAccountCatalog::new();

    // when: an account whose address is invalid is put back
    let put_back = catalog.put_back(json!({
        "listed": [{
            "id": AccountId::generate(clock::at(1_000)).to_string(),
            "version": 1,
            "name": "Ada",
            "email": "no address",
            "verified": true,
            "operator": false,
            "signed_up_at": "2026-01-01T00:00:00Z",
            "locks": [],
            "second_factor": false,
            "deletion": null
        }],
        "holdings": [],
        "disbanded": []
    }));

    // then: it is refused
    assert!(put_back.is_err());
}
