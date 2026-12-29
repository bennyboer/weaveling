use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryKnownTrash;
use crate::KnownTrash;

#[tokio::test]
async fn what_was_heard_put_back_reads_as_it_was() {
    // given: one scene heard in the trash and another restored
    let heard = InMemoryKnownTrash::new(InMemoryTombstones::new());
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    heard
        .note(&mut transaction, "scene", "scene_1", true, 3)
        .await
        .expect("noting should succeed");
    heard
        .note(&mut transaction, "scene", "scene_2", false, 4)
        .await
        .expect("noting should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into one begun anew
    let begun_anew = InMemoryKnownTrash::new(InMemoryTombstones::new());
    begun_anew
        .put_back(heard.held())
        .expect("it reads back what it wrote");

    // then: the same scene lies in the trash
    assert_eq!(
        begun_anew
            .in_the_trash_among(None, "scene", &["scene_1", "scene_2"])
            .await
            .expect("asking should succeed"),
        ["scene_1".to_owned()].into()
    );
    // and: it holds what was held, versions included
    assert_eq!(begun_anew.held(), heard.held());
}

#[test]
fn what_is_not_a_list_of_things_heard_is_unreadable() {
    // given: a table of what was heard
    let heard = InMemoryKnownTrash::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = heard.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
