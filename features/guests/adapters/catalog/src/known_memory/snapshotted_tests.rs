use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use guests_core::{
    GuestName, KnownAs, KnownProjectGuestCatalog, KnownProjectGuestId, KnownProjectGuestSummary,
    ProjectLink, ReadingCopyLink, Subject,
};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryKnownProjectGuestCatalog;

fn a_copy(link: &str) -> Subject {
    Subject::ReadingCopy(ReadingCopyLink::from(link))
}

#[tokio::test]
async fn the_known_guests_put_back_are_reachable_as_they_were() {
    // given: a guest known by their address who joined two copies,
    // and an account known in the same project
    let catalog = InMemoryKnownProjectGuestCatalog::new(InMemoryTombstones::new());
    let project = ProjectLink::from("project_1");
    let address = EmailAddress::new("ada@example.com").expect("a valid address");
    let by_address = KnownProjectGuestSummary {
        id: KnownProjectGuestId::of(&project, &KnownAs::Address(address.clone())),
        version: Version::of(3),
        project: project.clone(),
        who: KnownAs::Address(address.clone()),
        name: Some(GuestName::kept("Ada".to_owned())),
        subjects: vec![a_copy("reading_copy_2"), a_copy("reading_copy_1")],
        invited_address: Some(address),
        with_guests: true,
        reachable: true,
        last_contacted_at: clock::at(1_000),
    };
    let account = AccountId::from("account_1");
    let by_account = KnownProjectGuestSummary {
        id: KnownProjectGuestId::of(&project, &KnownAs::Account(account.clone())),
        version: Version::of(1),
        project: project.clone(),
        who: KnownAs::Account(account),
        name: None,
        subjects: vec![a_copy("reading_copy_1")],
        invited_address: None,
        with_guests: false,
        reachable: true,
        last_contacted_at: clock::at(2_000),
    };
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&by_address, &by_account] {
        catalog
            .remember(&mut transaction, summary)
            .await
            .expect("remembering should succeed");
    }
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryKnownProjectGuestCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: both are reachable in the project as they were
    assert_eq!(
        begun_anew
            .reachable_in(&project)
            .await
            .expect("listing should succeed"),
        vec![by_address, by_account]
    );
    // and: it holds the same
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn a_known_guest_whose_address_is_no_address_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryKnownProjectGuestCatalog::new(InMemoryTombstones::new());

    // when: a known guest is put back whose address is no address
    let put_back = catalog.put_back(json!([{
        "id": "known_project_guest_0000000000000000000000",
        "version": 1,
        "project": "project_1",
        "who": { "Address": "not an address" },
        "name": null,
        "subjects": [],
        "invited_address": null,
        "with_guests": false,
        "reachable": true,
        "last_contacted_at": "2026-01-01T00:00:00Z"
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
