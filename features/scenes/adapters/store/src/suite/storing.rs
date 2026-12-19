use scenes_core::{Scene, SceneStore, StoreError};

use super::Committing;

pub async fn create_then_load_returns_the_prose(store: &Committing<'_, impl SceneStore>) {
    // given: a scene with prose
    let id = super::an_id(1_000);

    // when: it is created and loaded
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");
    let found = store.load(id).await.expect("load should find the scene");

    // then: its prose comes back
    assert_eq!(found.text(), "The loom stood silent.");
    // and: so does its id
    assert_eq!(found.id(), id);
}

pub async fn an_empty_scene_can_be_stored(store: &Committing<'_, impl SceneStore>) {
    // given: an empty scene
    let id = super::an_id(1_000);

    // when: it is created
    store
        .create(&Scene::empty(id, super::a_project()))
        .await
        .expect("create should succeed");

    // then: it loads without prose
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(found.text(), "");
}

pub async fn load_missing_scene_is_not_found(store: &Committing<'_, impl SceneStore>) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: it is loaded
    let error = store
        .load(missing)
        .await
        .expect_err("load should not find the scene");

    // then: it is not found
    assert!(
        matches!(&error, StoreError::NotFound(id) if *id == missing),
        "expected NotFound({missing}), got {error:?}"
    );
}

pub async fn create_rejects_a_duplicate_id(store: &Committing<'_, impl SceneStore>) {
    // given: a stored scene
    let id = super::an_id(1_000);
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("first create should succeed");

    // when: another scene of the same id is created
    let error = store
        .create(&super::a_scene(id, "Something else entirely."))
        .await
        .expect_err("second create should conflict");

    // then: it conflicts
    assert!(
        matches!(&error, StoreError::Conflict(existing) if *existing == id),
        "expected Conflict({id}), got {error:?}"
    );
}

pub async fn a_rejected_create_leaves_the_stored_scene_untouched(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a stored scene
    let id = super::an_id(1_000);
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("first create should succeed");

    // when: another scene of the same id is created
    let _ = store
        .create(&super::a_scene(id, "Something else entirely."))
        .await;

    // then: the stored scene keeps its prose
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(found.text(), "The loom stood silent.");
}

pub async fn absorb_missing_scene_is_not_found(store: &Committing<'_, impl SceneStore>) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: an update to it is applied
    let error = store
        .apply(missing, &super::a_paragraph("into the void"))
        .await
        .expect_err("apply should not find the scene");

    // then: it is not found
    assert!(
        matches!(&error, StoreError::NotFound(id) if *id == missing),
        "expected NotFound({missing}), got {error:?}"
    );
}

pub async fn absorbed_updates_are_visible_on_load(store: &Committing<'_, impl SceneStore>) {
    // given: an empty stored scene
    let id = super::an_id(1_000);
    store
        .create(&Scene::empty(id, super::a_project()))
        .await
        .expect("create should succeed");

    // when: an update is applied to it
    store
        .apply(id, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("apply should succeed");

    // then: it loads with the update's prose
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(found.text(), "The loom stood silent.");
}

pub async fn absorbing_the_same_update_twice_changes_nothing(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: an empty stored scene
    let id = super::an_id(1_000);
    store
        .create(&Scene::empty(id, super::a_project()))
        .await
        .expect("create should succeed");
    // and: an update
    let update = super::a_paragraph("The loom stood silent.");

    // when: the update is applied twice
    store.apply(id, &update).await.expect("first apply");
    store.apply(id, &update).await.expect("second apply");

    // then: its prose is there once
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(
        found.text(),
        "The loom stood silent.",
        "a repeated update must not duplicate the prose"
    );
}

pub async fn updates_absorbed_in_either_order_converge(store: &Committing<'_, impl SceneStore>) {
    // given: two updates
    let ada = super::a_paragraph("Ada wrote this.");
    let bo = super::a_paragraph("Bo wrote this.");
    // and: two empty stored scenes
    let one = super::an_id(1_000);
    let other = super::an_id(2_000);
    for id in [one, other] {
        store
            .create(&Scene::empty(id, super::a_project()))
            .await
            .expect("create should succeed");
    }

    // when: each scene takes both updates in a different order
    store.apply(one, &ada).await.expect("apply ada");
    store.apply(one, &bo).await.expect("apply bo");
    store.apply(other, &bo).await.expect("apply bo");
    store.apply(other, &ada).await.expect("apply ada");

    // then: both scenes hold the same prose
    let first = store.load(one).await.expect("load one").text();
    let second = store.load(other).await.expect("load other").text();
    assert_eq!(first, second, "apply order must not matter");
    // and: it holds both updates
    assert!(first.contains("Ada wrote this."));
    assert!(first.contains("Bo wrote this."));
}

pub async fn an_unusable_update_is_refused_and_changes_nothing(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a stored scene with prose
    let id = super::an_id(1_000);
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");

    // when: an unusable update is applied
    let error = store
        .apply(id, &[255, 255, 255, 255])
        .await
        .expect_err("garbage must not be accepted");

    // then: it is refused
    assert!(
        matches!(&error, StoreError::Unusable(bad) if *bad == id),
        "expected Unusable({id}), got {error:?}"
    );
    // and: the scene is as it was
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(
        found.text(),
        "The loom stood silent.",
        "a refused update must leave the scene as it was"
    );
}

pub async fn delete_removes_the_scene(store: &Committing<'_, impl SceneStore>) {
    // given: a stored scene
    let id = super::an_id(1_000);
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");

    // when: it is deleted
    store.delete(id).await.expect("delete should succeed");

    // then: it is not found
    let found = store.load(id).await;
    assert!(
        matches!(&found, Err(StoreError::NotFound(gone)) if *gone == id),
        "expected NotFound({id}) after delete, got {found:?}"
    );
}

pub async fn delete_missing_scene_is_not_found(store: &Committing<'_, impl SceneStore>) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: it is deleted
    let error = store
        .delete(missing)
        .await
        .expect_err("delete should not find the scene");

    // then: it is not found
    assert!(
        matches!(&error, StoreError::NotFound(id) if *id == missing),
        "expected NotFound({missing}), got {error:?}"
    );
}

pub async fn a_loaded_scene_still_knows_its_project(store: &Committing<'_, impl SceneStore>) {
    // given: a stored scene
    let id = super::an_id(1_000);
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");

    // when: it is loaded
    let found = store.load(id).await.expect("load should find the scene");

    // then: it knows its project
    assert_eq!(found.project(), &super::a_project());
}
