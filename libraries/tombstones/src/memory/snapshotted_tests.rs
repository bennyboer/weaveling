use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryTombstones;
use crate::Tombstones;

#[tokio::test]
async fn the_tombstones_put_back_are_laid_as_they_were() {
    // given: two tombstones laid
    let tombstones = InMemoryTombstones::new();
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    tombstones
        .lay(&mut transaction, "project", "project_1", clock::at(1_000))
        .await
        .expect("laying should succeed");
    tombstones
        .lay(&mut transaction, "scene", "scene_7", clock::at(2_000))
        .await
        .expect("laying should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into tombstones begun anew
    let begun_anew = InMemoryTombstones::new();
    begun_anew
        .put_back(tombstones.held())
        .expect("the tombstones read back what they wrote");

    // then: each is laid at the same moment
    assert_eq!(
        begun_anew
            .laid_at(None, "project", "project_1")
            .await
            .expect("reading should succeed"),
        Some(clock::at(1_000))
    );
    assert_eq!(
        begun_anew
            .laid_at(None, "scene", "scene_7")
            .await
            .expect("reading should succeed"),
        Some(clock::at(2_000))
    );
}

#[test]
fn what_is_not_a_list_of_tombstones_is_unreadable() {
    // given: tombstones
    let tombstones = InMemoryTombstones::new();

    // when: something else is put back
    let put_back = tombstones.put_back(json!({ "laid": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
