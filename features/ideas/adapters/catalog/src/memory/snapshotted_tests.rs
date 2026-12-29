use eventsourcing::Version;
use ideas_core::{IdeaCatalog, IdeaId, IdeaSummary, ProjectLink};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryIdeaCatalog;
use crate::suite;

#[tokio::test]
async fn the_ideas_put_back_are_listed_as_they_were() {
    // given: two ideas of one project and one of another
    let catalog = InMemoryIdeaCatalog::new(InMemoryTombstones::new());
    let first = suite::a_summary(IdeaId::generate(clock::at(1_000)), "project_a", "First");
    let second = IdeaSummary {
        version: Version::of(3),
        ..suite::a_summary(IdeaId::generate(clock::at(2_000)), "project_a", "Second")
    };
    let elsewhere = suite::a_summary(IdeaId::generate(clock::at(3_000)), "project_b", "Other");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&first, &second, &elsewhere] {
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
    let begun_anew = InMemoryIdeaCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: each project lists its ideas as they were
    assert_eq!(
        begun_anew
            .in_project(&ProjectLink::from("project_a"))
            .await
            .expect("listing should succeed"),
        vec![second, first]
    );
    assert_eq!(
        begun_anew
            .in_project(&ProjectLink::from("project_b"))
            .await
            .expect("listing should succeed"),
        vec![elsewhere]
    );
    // and: both hold the same
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_list_of_ideas_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryIdeaCatalog::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = catalog.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}

#[test]
fn an_idea_with_a_title_breaking_lines_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryIdeaCatalog::new(InMemoryTombstones::new());

    // when: an idea with a title breaking lines is put back
    let put_back = catalog.put_back(json!([{
        "id": IdeaId::generate(clock::at(1_000)).to_string(),
        "version": 1,
        "project": "project_a",
        "title": "one\nother"
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
