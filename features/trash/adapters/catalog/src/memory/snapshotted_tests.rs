use eventsourcing::AccountId;
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};
use trash_core::{Kind, Listed, ProjectLink, TrashList};

use super::InMemoryTrashList;

fn listed(kind: Kind, id: &str, trashed_at: i64) -> Listed {
    Listed {
        kind,
        id: id.to_owned(),
        project: ProjectLink::from("project_1"),
        title: format!("The {id}"),
        deleted_by: Some(AccountId::from("account_ada")),
        trashed_at: clock::at(trashed_at),
        until: clock::at(trashed_at + 1_000),
        private: false,
        taken_along: 0,
        within: None,
    }
}

#[tokio::test]
async fn the_list_put_back_reads_as_it_was() {
    // given: a scene and an idea in the trash, and an idea restored
    let list = InMemoryTrashList::new(InMemoryTombstones::new());
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    list.put_in(&mut transaction, &listed(Kind::Scene, "scene_1", 1_000), 3)
        .await
        .expect("putting in should succeed");
    list.put_in(&mut transaction, &listed(Kind::Idea, "idea_1", 2_000), 2)
        .await
        .expect("putting in should succeed");
    list.take_out(
        &mut transaction,
        Kind::Idea,
        "idea_2",
        &ProjectLink::from("project_1"),
        4,
    )
    .await
    .expect("taking out should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a list begun anew
    let begun_anew = InMemoryTrashList::new(InMemoryTombstones::new());
    begun_anew
        .put_back(list.held())
        .expect("the list reads back what it wrote");

    // then: the project's trash lists the same things
    assert_eq!(
        begun_anew
            .in_project(&ProjectLink::from("project_1"), None, None, 10)
            .await
            .expect("reading should succeed"),
        vec![
            listed(Kind::Idea, "idea_1", 2_000),
            listed(Kind::Scene, "scene_1", 1_000),
        ]
    );
    // and: it holds what the list held, versions and the restored idea included
    assert_eq!(begun_anew.held(), list.held());
}

#[test]
fn what_is_not_a_list_of_the_trash_is_unreadable() {
    // given: a trash list
    let list = InMemoryTrashList::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = list.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
