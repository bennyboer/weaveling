use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryTrash;
use crate::{Trash, Trashed};

#[tokio::test]
async fn what_is_put_back_into_the_trash_falls_due_as_it_would_have() {
    // given: two things put into the trash, kept until different moments
    let trash = InMemoryTrash::new();
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    trash
        .put_into(&mut transaction, "project", "project_1", clock::at(2_000))
        .await
        .expect("putting into the trash should succeed");
    trash
        .put_into(&mut transaction, "scene", "scene_7", clock::at(1_000))
        .await
        .expect("putting into the trash should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a trash begun anew
    let begun_anew = InMemoryTrash::new();
    begun_anew
        .put_back(trash.held())
        .expect("the trash reads back what it wrote");

    // then: only the scene is due before the project's moment
    assert_eq!(
        begun_anew
            .due(clock::at(1_500), 10)
            .await
            .expect("reading should succeed"),
        vec![Trashed {
            kind: "scene".to_owned(),
            id: "scene_7".to_owned(),
        }]
    );

    // and: both are due once the project's moment passed, the scene first
    assert_eq!(
        begun_anew
            .due(clock::at(2_000), 10)
            .await
            .expect("reading should succeed"),
        vec![
            Trashed {
                kind: "scene".to_owned(),
                id: "scene_7".to_owned(),
            },
            Trashed {
                kind: "project".to_owned(),
                id: "project_1".to_owned(),
            },
        ]
    );
}

#[test]
fn what_is_not_a_list_of_trashed_things_is_unreadable() {
    // given: a trash
    let trash = InMemoryTrash::new();

    // when: something else is put back
    let put_back = trash.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
