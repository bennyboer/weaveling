use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryBelongings;
use crate::Belongings;

#[tokio::test]
async fn the_belongings_put_back_belong_as_they_did() {
    // given: a scene belonging to a project and an account, and a chapter to a project
    let belongings = InMemoryBelongings::new(InMemoryTombstones::new());
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    belongings
        .remember(&mut transaction, "scene", "scene_1", "project", "project_1")
        .await
        .expect("remembering should succeed");
    belongings
        .remember(
            &mut transaction,
            "scene",
            "scene_1",
            "account",
            "account_ada",
        )
        .await
        .expect("remembering should succeed");
    belongings
        .remember(
            &mut transaction,
            "chapter",
            "chapter_2",
            "project",
            "project_2",
        )
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into belongings begun anew
    let begun_anew = InMemoryBelongings::new(InMemoryTombstones::new());
    begun_anew
        .put_back(belongings.held())
        .expect("the belongings read back what they wrote");

    // then: each owner is known as before
    assert_eq!(
        begun_anew
            .owner_of("scene", "scene_1", "project")
            .await
            .expect("reading should succeed"),
        Some("project_1".to_owned())
    );
    assert_eq!(
        begun_anew
            .owner_of("scene", "scene_1", "account")
            .await
            .expect("reading should succeed"),
        Some("account_ada".to_owned())
    );
    assert_eq!(
        begun_anew
            .owner_of("chapter", "chapter_2", "project")
            .await
            .expect("reading should succeed"),
        Some("project_2".to_owned())
    );
}

#[test]
fn what_is_not_a_list_of_belongings_is_unreadable() {
    // given: belongings
    let belongings = InMemoryBelongings::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = belongings.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
