use scenes_core::{SceneStore, StoreError};

use super::Committing;

pub async fn a_new_scene_has_no_linked_ideas(store: &Committing<'_, impl SceneStore>) {
    // given: a new scene
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: it is loaded
    let found = store.load(id).await.expect("load should find the scene");

    // then: it has no linked ideas
    assert!(found.ideas().is_empty());
}

pub async fn linked_ideas_come_back_in_the_order_they_were_linked(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: ideas are linked to it out of their sort order
    for idea in ["idea_c", "idea_a", "idea_b"] {
        store
            .link(id, &super::an_idea(idea))
            .await
            .expect("link should succeed");
    }

    // then: they come back in the order they were linked
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(
        found.ideas(),
        &[
            super::an_idea("idea_c"),
            super::an_idea("idea_a"),
            super::an_idea("idea_b")
        ],
        "the author reads this list as the order they reached for the ideas, not the order \
         the ids happen to sort in"
    );
}

pub async fn linking_the_same_idea_twice_is_one_link(store: &Committing<'_, impl SceneStore>) {
    // given: a scene
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: the same idea is linked to it twice
    for _ in 0..2 {
        store
            .link(id, &super::an_idea("idea_1"))
            .await
            .expect("a repeated link is not a failure");
    }

    // then: it is linked once
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(found.ideas(), &[super::an_idea("idea_1")]);
}

pub async fn unlinking_takes_away_only_that_idea(store: &Committing<'_, impl SceneStore>) {
    // given: a scene with two linked ideas
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    for idea in ["idea_1", "idea_2"] {
        store
            .link(id, &super::an_idea(idea))
            .await
            .expect("link should succeed");
    }

    // when: one is unlinked
    store
        .unlink(id, &super::an_idea("idea_1"))
        .await
        .expect("unlink should succeed");

    // then: only the other is linked
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(found.ideas(), &[super::an_idea("idea_2")]);
}

pub async fn unlinking_an_idea_never_linked_is_harmless(store: &Committing<'_, impl SceneStore>) {
    // given: a scene
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // then: unlinking an idea it never linked succeeds
    store
        .unlink(id, &super::an_idea("idea_elsewhere"))
        .await
        .expect("nothing to unlink is not a failure");
}

pub async fn linking_to_a_missing_scene_is_not_found(store: &Committing<'_, impl SceneStore>) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: an idea is linked to it and unlinked from it
    let linked = store.link(missing, &super::an_idea("idea_1")).await;
    let unlinked = store.unlink(missing, &super::an_idea("idea_1")).await;

    // then: linking finds no scene
    assert!(
        matches!(&linked, Err(StoreError::NotFound(id)) if *id == missing),
        "expected NotFound({missing}) on link, got {linked:?}"
    );
    // and: neither does unlinking
    assert!(
        matches!(&unlinked, Err(StoreError::NotFound(id)) if *id == missing),
        "expected NotFound({missing}) on unlink, got {unlinked:?}"
    );
}

pub async fn unlinking_an_idea_everywhere_reaches_every_scene(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: two scenes, each linked to the same two ideas
    let one = super::an_id(1_000);
    let other = super::an_id(2_000);
    for id in [one, other] {
        super::an_empty_scene(store, id).await;
        for idea in ["idea_gone", "idea_kept"] {
            store
                .link(id, &super::an_idea(idea))
                .await
                .expect("link should succeed");
        }
    }

    // when: one idea is unlinked everywhere
    store
        .unlink_everywhere(&super::an_idea("idea_gone"))
        .await
        .expect("unlinking everywhere should succeed");

    // then: each scene keeps only the other idea
    for id in [one, other] {
        let found = store.load(id).await.expect("load should find the scene");
        assert_eq!(
            found.ideas(),
            &[super::an_idea("idea_kept")],
            "a discarded idea is unlinked from every scene that linked it, and only that idea is"
        );
    }
}

pub async fn links_survive_further_writing(store: &Committing<'_, impl SceneStore>) {
    // given: a scene with a linked idea
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    store
        .link(id, &super::an_idea("idea_1"))
        .await
        .expect("link should succeed");

    // when: more is written in it
    store
        .apply(id, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("apply should succeed");

    // then: the idea is still linked
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(
        found.ideas(),
        &[super::an_idea("idea_1")],
        "writing rewrites the stored scene, and the links must ride along"
    );
}

pub async fn linking_leaves_the_title_and_the_text_alone(store: &Committing<'_, impl SceneStore>) {
    // given: a titled scene with prose
    let id = super::an_id(1_000);
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");
    store
        .retitle(id, &super::a_title("The loom"))
        .await
        .expect("retitle should succeed");

    // when: an idea is linked to it
    store
        .link(id, &super::an_idea("idea_1"))
        .await
        .expect("link should succeed");

    // then: its title is as it was
    let found = store.load(id).await.expect("load should find the scene");
    assert_eq!(found.title(), &super::a_title("The loom"));
    // and: so is its prose
    assert_eq!(found.text(), "The loom stood silent.");
}
