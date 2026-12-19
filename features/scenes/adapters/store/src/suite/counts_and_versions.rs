use scenes_core::{SceneId, SceneStore, StoreError};

use super::Committing;

pub async fn announcing_a_word_count_for_a_missing_scene_is_not_found(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: its word count is announced
    let error = store
        .announce_word_count(missing, 42)
        .await
        .expect_err("announcing should not find the scene");

    // then: it is not found
    assert!(
        matches!(&error, StoreError::NotFound(id) if *id == missing),
        "expected NotFound({missing}), got {error:?}"
    );
}

async fn untold(store: &Committing<'_, impl SceneStore>) -> Vec<SceneId> {
    store
        .untold(10)
        .await
        .expect("asking what is untold should succeed")
}

pub async fn writing_leaves_a_scene_owing_its_count_until_the_count_is_told(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: two empty scenes
    let (written, quiet) = (super::an_id(1_000), super::an_id(2_000));
    super::an_empty_scene(store, written).await;
    super::an_empty_scene(store, quiet).await;
    // and: neither owes a count
    assert!(
        untold(store).await.is_empty(),
        "a scene only made owes no count"
    );

    // when: one is written in
    store
        .apply(written, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("writing should succeed");
    // then: it alone owes a count
    assert_eq!(
        untold(store).await,
        vec![written],
        "the prose and the count it owes are kept together, so a crash cannot lose the debt"
    );

    // when: its count is told
    store
        .announce_word_count(written, 4)
        .await
        .expect("announcing should succeed");
    // then: none owes a count
    assert!(untold(store).await.is_empty());
}

pub async fn a_count_as_of_an_older_version_leaves_the_newer_writing_owed(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene written in
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    store
        .apply(id, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("writing should succeed");
    let counted_as_of = store
        .prose_version_of(id)
        .await
        .expect("the prose has a version");
    // and: written in again since
    store
        .apply(id, &super::a_paragraph("Then it spoke."))
        .await
        .expect("writing should succeed");

    // when: a count as of the first writing is told
    store
        .announce_word_count_as_of(id, 4, counted_as_of)
        .await
        .expect("announcing should succeed");

    // then: it still owes a count
    assert_eq!(
        untold(store).await,
        vec![id],
        "what was written after the words were read is not in the count, so it is still owed"
    );

    // when: a count as of now is told
    store
        .announce_word_count(id, 7)
        .await
        .expect("announcing should succeed");
    // then: it owes none
    assert!(untold(store).await.is_empty());
}

pub async fn the_version_of_a_missing_scene_is_not_found(store: &Committing<'_, impl SceneStore>) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: its version is asked for
    let error = store
        .version_of(missing)
        .await
        .expect_err("there is no version of what is not there");

    // then: it is not found
    assert!(matches!(&error, StoreError::NotFound(id) if *id == missing));
}

pub async fn a_transaction_is_told_the_version_it_moved_the_scene_to(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene written in once
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    store
        .apply(id, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("writing should succeed");

    // when: a transaction retitles it and asks for its version
    let mut transaction = store.begun().await.expect("beginning should succeed");
    let before = store
        .uncommitted()
        .version_within(&mut transaction, id)
        .await
        .expect("the scene has a version");
    store
        .uncommitted()
        .retitle(&mut transaction, id, &super::a_title("The loom"))
        .await
        .expect("retitling should succeed");
    let after = store
        .uncommitted()
        .version_within(&mut transaction, id)
        .await
        .expect("the scene has a version");
    transaction
        .finish()
        .await
        .expect("committing should succeed");

    // then: it was told the version the writing left untouched, and the one its own retitling moved it to
    assert_eq!(
        (before, after),
        (0, 1),
        "the prose counts its own versions, so writing does not move the scene's"
    );
    // and: that is the version the scene is at
    assert_eq!(
        store.version_of(id).await.expect("the scene has a version"),
        1
    );
}

pub async fn the_prose_version_of_a_missing_scene_is_not_found(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: the version of its prose is asked for
    let error = store
        .prose_version_of(missing)
        .await
        .expect_err("there is no version of what is not there");

    // then: it is not found
    assert!(matches!(&error, StoreError::NotFound(id) if *id == missing));
}

pub async fn the_prose_and_the_scene_count_their_versions_apart(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: an empty scene
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: it is written in twice
    store
        .apply(id, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("writing should succeed");
    store
        .apply(id, &super::a_paragraph("Then it spoke."))
        .await
        .expect("writing should succeed");
    // then: the prose moved twice and the scene not at all
    assert_eq!(
        (
            store
                .prose_version_of(id)
                .await
                .expect("the prose has a version"),
            store.version_of(id).await.expect("the scene has a version"),
        ),
        (2, 0),
        "typing must not make a retitle read before it look outdated"
    );

    // when: it is retitled, linked and unlinked
    store
        .retitle(id, &super::a_title("The loom"))
        .await
        .expect("retitling should succeed");
    store
        .link(id, &super::an_idea("idea_1"))
        .await
        .expect("linking should succeed");
    store
        .unlink(id, &super::an_idea("idea_1"))
        .await
        .expect("unlinking should succeed");
    // then: the scene moved three times and the prose not at all
    assert_eq!(
        (
            store
                .prose_version_of(id)
                .await
                .expect("the prose has a version"),
            store.version_of(id).await.expect("the scene has a version"),
        ),
        (2, 3),
        "what the scene's routes change leaves the count of the prose owed or not as it was"
    );
}

pub async fn the_version_within_a_transaction_of_a_missing_scene_is_not_found(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: a transaction asks for its version
    let mut transaction = store.begun().await.expect("beginning should succeed");
    let error = store
        .uncommitted()
        .version_within(&mut transaction, missing)
        .await
        .expect_err("there is no version of what is not there");

    // then: it is not found
    assert!(matches!(&error, StoreError::NotFound(id) if *id == missing));
}

pub async fn a_write_rolled_back_owes_no_count(store: &Committing<'_, impl SceneStore>) {
    // given: an empty scene
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: a writing in it is dropped with its transaction
    let mut transaction = store.begun().await.expect("beginning should succeed");
    store
        .uncommitted()
        .apply(&mut transaction, id, &super::a_paragraph("Never kept."))
        .await
        .expect("writing should succeed");
    drop(transaction);

    // then: it owes no count
    assert!(untold(store).await.is_empty());
}
