use scenes_core::{ProjectLink, Scene, SceneStore};

use super::Committing;

pub async fn a_project_lists_its_own_scenes_in_order(store: &Committing<'_, impl SceneStore>) {
    // given: two scenes created out of order
    let first = super::an_id(1_000);
    let second = super::an_id(2_000);
    for id in [second, first] {
        store
            .create(&Scene::empty(id, super::a_project()))
            .await
            .expect("create should succeed");
    }

    // when: the project's scenes are listed
    let found = store
        .in_project(&super::a_project(), None, 10)
        .await
        .expect("listing should succeed");

    // then: they come in order
    assert_eq!(found, vec![first, second]);
}

pub async fn another_project_sees_none_of_them(store: &Committing<'_, impl SceneStore>) {
    // given: a scene in one project
    let mine = super::an_id(1_000);
    store
        .create(&Scene::empty(mine, super::a_project()))
        .await
        .expect("create should succeed");

    // when: another project's scenes are listed
    let found = store
        .in_project(&ProjectLink::from("project_2"), None, 10)
        .await
        .expect("listing should succeed");

    // then: there are none
    assert!(
        found.is_empty(),
        "a sweep must never reach into another author's project, got {found:?}"
    );
}

pub async fn listing_resumes_after_the_cursor(store: &Committing<'_, impl SceneStore>) {
    // given: three scenes in a project
    let first = super::an_id(1_000);
    let second = super::an_id(2_000);
    let third = super::an_id(3_000);
    for id in [first, second, third] {
        store
            .create(&Scene::empty(id, super::a_project()))
            .await
            .expect("create should succeed");
    }

    // when: they are listed two at a time, each batch after the last
    let batch = store
        .in_project(&super::a_project(), None, 2)
        .await
        .expect("first batch should succeed");
    let rest = store
        .in_project(&super::a_project(), batch.last().copied(), 2)
        .await
        .expect("second batch should succeed");

    // then: the first batch holds the first two
    assert_eq!(batch, vec![first, second]);
    // and: the next one the rest
    assert_eq!(
        rest,
        vec![third],
        "without an exclusive cursor a sweep hands itself the same batch forever"
    );
}

pub async fn listing_past_the_last_scene_is_empty(store: &Committing<'_, impl SceneStore>) {
    // given: a project of one scene
    let only = super::an_id(1_000);
    store
        .create(&Scene::empty(only, super::a_project()))
        .await
        .expect("create should succeed");

    // when: its scenes after that one are listed
    let found = store
        .in_project(&super::a_project(), Some(only), 10)
        .await
        .expect("listing should succeed");

    // then: there are none
    assert!(found.is_empty(), "expected nothing after the last id");
}

pub async fn a_deleted_scene_leaves_the_listing(store: &Committing<'_, impl SceneStore>) {
    // given: a stored scene
    let id = super::an_id(1_000);
    store
        .create(&Scene::empty(id, super::a_project()))
        .await
        .expect("create should succeed");

    // when: it is deleted
    store.delete(id).await.expect("delete should succeed");

    // then: its project lists nothing
    let found = store
        .in_project(&super::a_project(), None, 10)
        .await
        .expect("listing should succeed");
    assert!(found.is_empty());
}

pub async fn every_scene_is_paged_through_in_order_whatever_its_project(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: three scenes of two projects, created out of order
    let first = super::an_id(1_000);
    let second = super::an_id(2_000);
    let third = super::an_id(3_000);
    for (id, project) in [
        (third, super::a_project()),
        (second, ProjectLink::from("project_2")),
        (first, super::a_project()),
    ] {
        store
            .create(&Scene::empty(id, project))
            .await
            .expect("create should succeed");
    }

    // when: the scenes are asked for, two at a time
    let page = store
        .ids_after(None, 2)
        .await
        .expect("paging should succeed");

    // then: they come in order, whatever project they are of
    assert_eq!(page, vec![first, second]);
    // and: the rest comes after the last of them
    assert_eq!(
        store
            .ids_after(Some(second), 2)
            .await
            .expect("paging should succeed"),
        vec![third]
    );
}
