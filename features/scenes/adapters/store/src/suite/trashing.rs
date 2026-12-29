use scenes_core::{SceneStore, StoreError};
use serde_json::json;
use time::{Duration, OffsetDateTime};

use super::{Committing, Workbench};

fn until() -> OffsetDateTime {
    clock::at(1_000 + 30 * 24 * 60 * 60)
}

pub async fn a_trashed_scene_stays_in_the_trash_until_it_is_restored(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: it is put into the trash
    let kept = store
        .trash(id, until())
        .await
        .expect("trash should succeed");

    // then: it stays there until the time given
    assert_eq!(kept, until());
    assert_eq!(
        store
            .trashed_until(None, id)
            .await
            .expect("asking should succeed"),
        Some(until())
    );
    // and: its version moved on
    assert_eq!(
        store.version_of(id).await.expect("version should be read"),
        1
    );

    // when: it is restored
    let restored = store.restore(id).await.expect("restore should succeed");

    // then: it is out of the trash, and its version moved on again
    assert!(restored, "the scene was in the trash");
    assert_eq!(
        store
            .trashed_until(None, id)
            .await
            .expect("asking should succeed"),
        None
    );
    assert_eq!(
        store.version_of(id).await.expect("version should be read"),
        2
    );
}

pub async fn a_scene_in_the_trash_owes_nothing_until_it_is_restored(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene written in, whose count is owed
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    store
        .apply(id, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("writing should succeed");

    // when: it is put into the trash
    store
        .trash(id, until())
        .await
        .expect("trash should succeed");

    // then: it is not among the scenes still to be told
    assert_eq!(
        store.untold(10).await.expect("asking should succeed"),
        vec![],
        "a scene in the trash cannot be told, so it must not hold back the others"
    );

    // when: it is restored
    store.restore(id).await.expect("restore should succeed");

    // then: its count is owed again
    assert_eq!(
        store.untold(10).await.expect("asking should succeed"),
        vec![id]
    );
}

pub async fn a_scene_trashed_again_stays_until_the_first_time_was_over(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene in the trash
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    store
        .trash(id, until())
        .await
        .expect("trash should succeed");

    // when: it is put into the trash again, for longer
    let later = until() + Duration::days(1);
    let kept = store.trash(id, later).await.expect("trash should succeed");

    // then: it stays until the first time
    assert_eq!(kept, until());
    assert_eq!(
        store.version_of(id).await.expect("version should be read"),
        1,
        "nothing changed the second time"
    );
}

pub async fn restoring_a_scene_not_in_the_trash_changes_nothing(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene not in the trash
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: it is restored
    let restored = store.restore(id).await.expect("restore should succeed");

    // then: it was not in the trash, and nothing changed
    assert!(!restored);
    assert_eq!(
        store.version_of(id).await.expect("version should be read"),
        0
    );
}

pub async fn trashing_or_restoring_a_missing_scene_is_not_found(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // then: trashing, restoring and asking about it are not found
    for error in [
        store.trash(missing, until()).await.map(|_| ()),
        store.restore(missing).await.map(|_| ()),
        store.trashed_until(None, missing).await.map(|_| ()),
    ] {
        assert!(
            matches!(&error, Err(StoreError::NotFound(id)) if *id == missing),
            "expected NotFound({missing}), got {error:?}"
        );
    }
}

pub async fn a_scene_in_the_trash_is_still_swept_and_deleted(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene in the trash
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    store
        .trash(id, until())
        .await
        .expect("trash should succeed");

    // then: a sweep of its project still finds it
    assert_eq!(
        store
            .in_project(&super::a_project(), None, 10)
            .await
            .expect("listing should succeed"),
        vec![id]
    );
    // and: it can be deleted
    store.delete(id).await.expect("delete should succeed");
    assert!(matches!(
        store.trashed_until(None, id).await,
        Err(StoreError::NotFound(_))
    ));
}

pub async fn trashing_in_a_dropped_transaction_leaves_the_scene_out_of_the_trash(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: it is put into the trash in a transaction that is dropped
    {
        let mut transaction = store.begun().await.expect("beginning should succeed");
        store
            .uncommitted()
            .trash(&mut transaction, id, until(), None)
            .await
            .expect("trash should succeed");
    }

    // then: it is not in the trash
    assert_eq!(
        store
            .trashed_until(None, id)
            .await
            .expect("asking should succeed"),
        None
    );
}

pub async fn trashing_and_restoring_are_told_once_each(bench: &impl Workbench) {
    // given: a scene with a title
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    store
        .retitle(id, &super::a_title("The loom"))
        .await
        .expect("retitle should succeed");

    // when: it is put into the trash twice, and restored twice
    for _ in 0..2 {
        store
            .trash(id, until())
            .await
            .expect("trash should succeed");
    }
    for _ in 0..2 {
        store.restore(id).await.expect("restore should succeed");
    }

    // then: one trashing with its title and who deleted it, and one restore are told
    let told: Vec<_> = super::told_after_creating(bench.enqueued().await)
        .into_iter()
        .filter(|(routing, _)| routing != "scene.retitled")
        .collect();
    assert_eq!(
        told,
        vec![
            (
                "scene.trashed".to_owned(),
                json!({
                    "scene": id.to_string(),
                    "project": "project_1",
                    "title": "The loom",
                    "until": until().unix_timestamp(),
                    "deleted_by": super::a_deleter().to_string(),
                    "version": 2
                })
            ),
            (
                "scene.restored".to_owned(),
                json!({ "scene": id.to_string(), "project": "project_1", "version": 3 })
            ),
        ]
    );
}
