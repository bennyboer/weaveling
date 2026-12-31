use outline_core::{Attachment, OutlineCatalog, OutlineId, ProjectLink};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryOutlineCatalog;
use crate::suite;

#[tokio::test]
async fn the_outlines_put_back_are_listed_and_hold_their_attachments_as_they_did() {
    // given: two outlines of a project, the first holding a scene and an idea at version 2
    let catalog = InMemoryOutlineCatalog::new(InMemoryTombstones::new());
    let first = suite::a_summary(OutlineId::generate(clock::at(1_000)), "project_a");
    let second = suite::a_summary(OutlineId::generate(clock::at(2_000)), "project_a");
    let scene = Attachment::scene("scene_1");
    let idea = Attachment::idea("idea_1");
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
        .holds(
            &mut transaction,
            first.id,
            2,
            &[scene.clone(), idea.clone()],
        )
        .await
        .expect("holding should succeed");
    catalog
        .holds(&mut transaction, second.id, 1, std::slice::from_ref(&scene))
        .await
        .expect("holding should succeed");
    // and: the second remembering a section removed long ago
    catalog
        .removed_since(&mut transaction, second.id, Some(clock::at(100)))
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryOutlineCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the project lists both outlines
    assert_eq!(
        begun_anew
            .in_project(&ProjectLink::from("project_a"))
            .await
            .expect("listing should succeed"),
        vec![first.clone(), second.clone()]
    );
    // and: each attachment is held by the outlines that held it
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    assert_eq!(
        begun_anew
            .outlines_holding(&mut transaction, &scene)
            .await
            .expect("asking should succeed"),
        vec![first.id, second.id]
    );
    assert_eq!(
        begun_anew
            .outlines_holding(&mut transaction, &idea)
            .await
            .expect("asking should succeed"),
        vec![first.id]
    );
    // and: an older index of the first outline still changes nothing
    begun_anew
        .holds(&mut transaction, first.id, 1, &[])
        .await
        .expect("holding should succeed");
    assert_eq!(
        begun_anew
            .outlines_holding(&mut transaction, &idea)
            .await
            .expect("asking should succeed"),
        vec![first.id]
    );
    // and: the second is still found as having removed a section long ago
    assert_eq!(
        begun_anew
            .removed_by(clock::at(500), 10)
            .await
            .expect("asking should succeed"),
        vec![second.id]
    );
    // and: both hold the same
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_catalog_of_outlines_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryOutlineCatalog::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = catalog.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}

#[test]
fn an_index_of_an_outline_whose_id_does_not_parse_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryOutlineCatalog::new(InMemoryTombstones::new());

    // when: an index of a broken outline id is put back
    let put_back = catalog.put_back(json!({
        "outlines": [],
        "attachments": [],
        "indexed": [{ "outline": "nonsense", "as_of": 1 }],
        "removals": []
    }));

    // then: it is refused
    assert!(put_back.is_err());
}
