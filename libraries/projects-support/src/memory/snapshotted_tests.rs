use eventsourcing::Version;
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryKnownProjects;
use crate::{KnownProjects, ProjectNames, ProjectTrash};

#[tokio::test]
async fn the_projects_put_back_are_known_as_they_were() {
    // given: one project named and in the trash, another only named
    let projects = InMemoryKnownProjects::new(InMemoryTombstones::new());
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    projects
        .remember_name(&mut transaction, "project_1", "Ashes", Version::of(1))
        .await
        .expect("remembering should succeed");
    projects
        .remember_trash(&mut transaction, "project_1", true, Version::of(2))
        .await
        .expect("remembering should succeed");
    projects
        .remember_name(&mut transaction, "project_2", "Embers", Version::of(3))
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into projects begun anew
    let begun_anew = InMemoryKnownProjects::new(InMemoryTombstones::new());
    begun_anew
        .put_back(projects.held())
        .expect("the projects read back what they wrote");

    // then: each keeps its name
    let names = begun_anew
        .names_of(None, &["project_1", "project_2"])
        .await
        .expect("reading should succeed");
    assert_eq!(names.get("project_1").map(String::as_str), Some("Ashes"));
    assert_eq!(names.get("project_2").map(String::as_str), Some("Embers"));

    // and: only the first is in the trash
    let in_the_trash = begun_anew
        .in_the_trash_among(None, &["project_1", "project_2"])
        .await
        .expect("reading should succeed");
    assert_eq!(
        in_the_trash.into_iter().collect::<Vec<_>>(),
        vec!["project_1"]
    );
}

#[tokio::test]
async fn the_versions_put_back_still_keep_older_news_out() {
    // given: projects put back from a name learned at version 5
    let projects = InMemoryKnownProjects::new(InMemoryTombstones::new());
    let transactions = InMemoryTransactions::new();
    let mut transaction = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    projects
        .remember_name(&mut transaction, "project_1", "Ashes", Version::of(5))
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
    let begun_anew = InMemoryKnownProjects::new(InMemoryTombstones::new());
    begun_anew
        .put_back(projects.held())
        .expect("the projects read back what they wrote");

    // when: an older name arrives
    let mut transaction = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    begun_anew
        .remember_name(&mut transaction, "project_1", "Embers", Version::of(4))
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // then: the name put back stays
    let names = begun_anew
        .names_of(None, &["project_1"])
        .await
        .expect("reading should succeed");
    assert_eq!(names.get("project_1").map(String::as_str), Some("Ashes"));
}

#[test]
fn what_is_not_a_list_of_projects_is_unreadable() {
    // given: known projects
    let projects = InMemoryKnownProjects::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = projects.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
