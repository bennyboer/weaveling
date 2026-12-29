use projects_core::{ProjectCatalog, ProjectId, ProjectSummary};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryProjectCatalog;
use crate::suite;

#[tokio::test]
async fn the_projects_put_back_are_listed_as_they_were() {
    // given: one project listed and one in the trash
    let catalog = InMemoryProjectCatalog::new(InMemoryTombstones::new());
    let listed = suite::a_summary(ProjectId::generate(clock::at(1_000)), "Listed");
    let trashed = ProjectSummary {
        trashed_until: Some(clock::at(9_000)),
        updated_at: clock::at(3_000),
        ..suite::a_summary(ProjectId::generate(clock::at(2_000)), "Trashed")
    };
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    catalog
        .remember(&mut transaction, &listed)
        .await
        .expect("remembering should succeed");
    catalog
        .remember(&mut transaction, &trashed)
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryProjectCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the listed project is listed as it was
    assert_eq!(
        begun_anew.all().await.expect("listing should succeed"),
        vec![listed]
    );
    // and: the trashed project is in the trash as it was
    assert_eq!(
        begun_anew
            .in_the_trash()
            .await
            .expect("listing should succeed"),
        vec![trashed]
    );
    // and: both hold the same
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_list_of_projects_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryProjectCatalog::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = catalog.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}

#[test]
fn a_project_with_an_id_that_does_not_parse_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryProjectCatalog::new(InMemoryTombstones::new());

    // when: a project with a broken id is put back
    let put_back = catalog.put_back(json!([{
        "id": "nonsense",
        "version": 1,
        "name": "Lost",
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z",
        "trashed_until": null
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
