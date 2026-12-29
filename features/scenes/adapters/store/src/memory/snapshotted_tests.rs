use scenes_core::SceneStore;
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemorySceneStore;
use crate::suite;

#[tokio::test]
async fn the_scenes_put_back_read_as_they_were() {
    // given: a scene written, titled, linked to an idea and told nothing of its last change
    let store = InMemorySceneStore::new();
    let id = suite::an_id(1_000);
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    store
        .create(&mut transaction, &suite::a_scene(id, "The loom hums."))
        .await
        .expect("creating should succeed");
    store
        .retitle(&mut transaction, id, &suite::a_title("The Loom"))
        .await
        .expect("retitling should succeed");
    store
        .link(&mut transaction, id, &suite::an_idea("idea_1"))
        .await
        .expect("linking should succeed");
    store
        .apply(&mut transaction, id, &suite::a_paragraph("A thread snaps."))
        .await
        .expect("applying should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a store begun anew
    let begun_anew = InMemorySceneStore::new();
    begun_anew
        .put_back(store.held())
        .expect("the store reads back what it wrote");

    // then: the scene reads as it did
    let scene = begun_anew.load(id).await.expect("the scene is back");
    let before = store.load(id).await.expect("the scene is there");
    assert_eq!(scene.text(), before.text());
    assert_eq!(scene.title(), &suite::a_title("The Loom"));
    assert_eq!(scene.ideas(), &[suite::an_idea("idea_1")]);
    assert_eq!(scene.project(), &suite::a_project());
    // and: its versions and that it is left untold are kept
    assert_eq!(begun_anew.version_of(id).await.expect("a version"), 2);
    assert_eq!(begun_anew.prose_version_of(id).await.expect("a version"), 1);
    assert_eq!(begun_anew.untold(10).await.expect("untold"), vec![id]);
    // and: it holds what the store held
    assert_eq!(begun_anew.held(), store.held());
}

#[test]
fn what_is_not_a_list_of_scenes_is_unreadable() {
    // given: a scene store
    let store = InMemorySceneStore::new();

    // when: something else is put back
    let put_back = store.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}

#[test]
fn a_scene_without_a_scene_id_is_unreadable() {
    // given: a scene store
    let store = InMemorySceneStore::new();

    // when: a scene is put back under an id that is none
    let put_back = store.put_back(json!([{
        "scene": "nonsense",
        "project": "project_1",
        "title": "",
        "ideas": [],
        "version": 0,
        "prose_version": 0,
        "state": [],
        "untold": false
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
