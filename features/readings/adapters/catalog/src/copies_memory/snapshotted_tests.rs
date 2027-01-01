use eventsourcing::{AccountId, Agent, GuestId};
use readings_core::{
    Extent, ProjectLink, ReadingCopyCatalog, ReadingCopyId, ReadingCopyName, ReadingCopySummary,
    Times,
};
use serde_json::json;
use snapshots::Snapshotted;
use time::Duration;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryReadingCopyCatalog;

fn a_copy(named: &str, made_by: Agent, made_at: i64, extent: Extent) -> ReadingCopySummary {
    let made_at = clock::at(made_at);

    ReadingCopySummary {
        copy: ReadingCopyId::generate(made_at),
        project: ProjectLink::from("project_loom"),
        name: ReadingCopyName::new(named).expect("a plain name is fine"),
        made_by,
        made_at,
        extent,
        times: Times {
            open_until: Some(made_at + Duration::days(30)),
            deleted_on: None,
        },
    }
}

#[tokio::test]
async fn the_reading_copies_put_back_are_listed_as_they_were() {
    // given: two reading copies remembered, made by an account and by a guest
    let catalog = InMemoryReadingCopyCatalog::new();
    let for_lena = a_copy(
        "For Lena",
        Agent::Account(AccountId::from("account_hedy")),
        1_000,
        Extent::Work,
    );
    let for_the_guest = a_copy(
        "For the guest",
        Agent::Guest(GuestId::from("guest_ada")),
        2_000,
        Extent::Scenes(3),
    );
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    catalog
        .remember(&mut transaction, &for_lena)
        .await
        .expect("remembering should succeed");
    catalog
        .remember(&mut transaction, &for_the_guest)
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryReadingCopyCatalog::new();
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the project lists both as they were
    assert_eq!(
        begun_anew
            .copies_of(&ProjectLink::from("project_loom"))
            .await
            .expect("listing should succeed"),
        vec![for_the_guest, for_lena]
    );

    // and: it writes what it was given
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn a_reading_copy_without_a_name_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryReadingCopyCatalog::new();
    let copy = ReadingCopyId::generate(clock::at(1_000));

    // when: a reading copy with a blank name is put back
    let put_back = catalog.put_back(json!([{
        "copy": copy.to_string(),
        "project": "project_loom",
        "name": " ",
        "made_by": "local",
        "made_at": "1970-01-01T00:16:40Z",
        "extent": "work",
        "open_until": null,
        "deleted_on": null
    }]));

    // then: it is refused, naming what could not be read
    assert!(put_back.is_err_and(|unreadable| unreadable.why.contains("reading copy's name")));
}
