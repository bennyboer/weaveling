use scenes_core::{Scene, SceneStore, StoreError};

use super::Committing;

pub async fn a_new_scene_starts_untitled(store: &Committing<'_, impl SceneStore>) {
    // given: a new stored scene
    let id = super::an_id(1_000);
    store
        .create(&Scene::empty(id, super::a_project()))
        .await
        .expect("create should succeed");

    // when: it is loaded
    let found = store.load(id).await.expect("load should find the scene");

    // then: it is untitled
    assert!(found.title().is_untitled());
}

pub async fn a_retitled_scene_keeps_its_title(store: &Committing<'_, impl SceneStore>) {
    // given: a stored scene
    let id = super::an_id(1_000);
    store
        .create(&Scene::empty(id, super::a_project()))
        .await
        .expect("create should succeed");

    // when: it is retitled
    store
        .retitle(id, &super::a_title("The loom"))
        .await
        .expect("retitle should succeed");

    // then: it loads with its title
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(found.title(), &super::a_title("The loom"));
}

pub async fn retitling_a_missing_scene_is_not_found(store: &Committing<'_, impl SceneStore>) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: it is retitled
    let error = store
        .retitle(missing, &super::a_title("Nowhere"))
        .await
        .expect_err("retitle should not find the scene");

    // then: it is not found
    assert!(
        matches!(&error, StoreError::NotFound(id) if *id == missing),
        "expected NotFound({missing}), got {error:?}"
    );
}

pub async fn retitling_leaves_the_text_as_it_was(store: &Committing<'_, impl SceneStore>) {
    // given: a stored scene with prose
    let id = super::an_id(1_000);
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");

    // when: it is retitled
    store
        .retitle(id, &super::a_title("The loom"))
        .await
        .expect("retitle should succeed");

    // then: its prose is as it was
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(found.text(), "The loom stood silent.");
}

pub async fn a_title_survives_further_writing(store: &Committing<'_, impl SceneStore>) {
    // given: a titled scene
    let id = super::an_id(1_000);
    store
        .create(&Scene::empty(id, super::a_project()))
        .await
        .expect("create should succeed");
    store
        .retitle(id, &super::a_title("The loom"))
        .await
        .expect("retitle should succeed");

    // when: more is written in it
    store
        .apply(id, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("apply should succeed");

    // then: it keeps its title
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(
        found.title(),
        &super::a_title("The loom"),
        "writing rewrites the stored scene, and the title must ride along rather than \
         reset to untitled with every keystroke"
    );
}
