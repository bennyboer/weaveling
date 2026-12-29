use boards_core::{BoardCatalog, BoardId, IdeaLink, ProjectLink};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryBoardCatalog;
use crate::suite;

#[tokio::test]
async fn the_boards_put_back_are_listed_and_hold_their_ideas_as_they_did() {
    // given: two boards of a project, the first holding two ideas and the second one of them
    let catalog = InMemoryBoardCatalog::new(InMemoryTombstones::new());
    let first = suite::a_summary(BoardId::generate(clock::at(1_000)), "project_a");
    let second = suite::a_summary(BoardId::generate(clock::at(2_000)), "project_a");
    let shared = IdeaLink::from("idea_shared");
    let alone = IdeaLink::from("idea_alone");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&first, &second] {
        catalog
            .remember(&mut transaction, summary)
            .await
            .expect("remembering should succeed");
    }
    catalog
        .holds(&mut transaction, first.id, &[alone.clone(), shared.clone()])
        .await
        .expect("holding should succeed");
    catalog
        .holds(&mut transaction, second.id, std::slice::from_ref(&shared))
        .await
        .expect("holding should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryBoardCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the project lists both boards
    assert_eq!(
        begun_anew
            .in_project(&ProjectLink::from("project_a"))
            .await
            .expect("listing should succeed"),
        vec![first.clone(), second.clone()]
    );
    // and: each idea is held by the boards that held it
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    assert_eq!(
        begun_anew
            .boards_holding(&mut transaction, &shared)
            .await
            .expect("asking should succeed"),
        vec![first.id, second.id]
    );
    assert_eq!(
        begun_anew
            .boards_holding(&mut transaction, &alone)
            .await
            .expect("asking should succeed"),
        vec![first.id]
    );
    // and: both hold the same
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_catalog_of_boards_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryBoardCatalog::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = catalog.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}

#[test]
fn pins_on_a_board_whose_id_does_not_parse_are_unreadable() {
    // given: a catalog
    let catalog = InMemoryBoardCatalog::new(InMemoryTombstones::new());

    // when: pins on a broken board id are put back
    let put_back = catalog.put_back(json!({
        "boards": [],
        "pins": [{ "board": "nonsense", "ideas": ["idea_1"] }]
    }));

    // then: it is refused
    assert!(put_back.is_err());
}
