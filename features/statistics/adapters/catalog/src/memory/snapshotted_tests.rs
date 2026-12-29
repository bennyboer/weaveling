use serde_json::json;
use snapshots::Snapshotted;
use statistics_core::{ProjectLink, SceneLink, WordCount, WordCountCatalog};
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryWordCountCatalog;

#[tokio::test]
async fn the_word_counts_put_back_read_as_they_were() {
    // given: two scenes of a project counted, one of them in the trash
    let catalog = InMemoryWordCountCatalog::new(InMemoryTombstones::new());
    let project = ProjectLink::from("project_1");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    catalog
        .keep(
            &mut transaction,
            &SceneLink::from("scene_1"),
            &project,
            120,
            3,
        )
        .await
        .expect("keeping should succeed");
    catalog
        .keep(
            &mut transaction,
            &SceneLink::from("scene_2"),
            &project,
            45,
            1,
        )
        .await
        .expect("keeping should succeed");
    catalog
        .note_trashing(&mut transaction, &SceneLink::from("scene_2"), true, 2)
        .await
        .expect("noting should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryWordCountCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the project counts the same words, leaving out the scene in the trash
    assert_eq!(
        begun_anew
            .in_project(&project)
            .await
            .expect("reading should succeed"),
        vec![WordCount {
            scene: SceneLink::from("scene_1"),
            words: 120,
        }]
    );
    // and: it holds what the catalog held, versions and the trash included
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_list_of_word_counts_is_unreadable() {
    // given: a word count catalog
    let catalog = InMemoryWordCountCatalog::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = catalog.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
