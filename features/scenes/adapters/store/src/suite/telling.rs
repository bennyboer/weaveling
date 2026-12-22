use std::collections::BTreeSet;

use scenes_core::{Block, Marks, Run, SceneStore, StoreError};
use serde_json::{Value, json};

use super::{Committing, Workbench};

pub async fn linking_an_idea_enqueues_one_message(bench: &impl Workbench) {
    // given: a scene
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: the same idea is linked to it twice
    for _ in 0..2 {
        store
            .link(id, &super::an_idea("idea_1"))
            .await
            .expect("link should succeed");
    }

    // then: one link is told
    assert_eq!(
        super::told_after_creating(bench.enqueued().await),
        vec![(
            "scene.idea-linked".to_owned(),
            json!({ "scene": id.to_string(), "project": "project_1", "idea": "idea_1", "version": 1 })
        )],
        "a link that was already there changes nothing, so a listener must not hear it twice"
    );
}

pub async fn unlinking_enqueues_only_for_a_link_that_was_there(bench: &impl Workbench) {
    // given: a scene with a linked idea
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    store
        .link(id, &super::an_idea("idea_1"))
        .await
        .expect("link should succeed");

    // when: that idea is unlinked
    store
        .unlink(id, &super::an_idea("idea_1"))
        .await
        .expect("unlink should succeed");
    // and: an idea never linked is unlinked
    store
        .unlink(id, &super::an_idea("idea_never"))
        .await
        .expect("unlinking nothing should succeed");

    // then: only the link and its unlinking are told, each with the scene's project
    let heard: Vec<(String, Value)> = super::told_after_creating(bench.enqueued().await)
        .into_iter()
        .map(|(routing, payload)| (routing, payload["project"].clone()))
        .collect();
    assert_eq!(
        heard,
        vec![
            ("scene.idea-linked".to_owned(), json!("project_1")),
            ("scene.idea-unlinked".to_owned(), json!("project_1")),
        ],
        "each names the scene's project, so a listener can tell where it happened"
    );
}

pub async fn every_change_to_the_title_or_links_of_a_scene_counts_up(bench: &impl Workbench) {
    // given: two scenes
    let store = &bench.committing();
    let id = super::an_id(1_000);
    let other = super::an_id(2_000);
    super::an_empty_scene(store, id).await;
    super::an_empty_scene(store, other).await;

    // when: they are linked, unlinked, retitled and written in, some of it changing nothing
    store
        .link(id, &super::an_idea("idea_1"))
        .await
        .expect("link should succeed");
    store
        .unlink(id, &super::an_idea("idea_never"))
        .await
        .expect("unlinking nothing should succeed");
    store
        .link(other, &super::an_idea("idea_1"))
        .await
        .expect("link should succeed");
    store
        .retitle(id, &super::a_title("The loom"))
        .await
        .expect("retitle should succeed");
    store
        .apply(id, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("apply should succeed");
    store
        .unlink(id, &super::an_idea("idea_1"))
        .await
        .expect("unlink should succeed");
    store
        .link(id, &super::an_idea("idea_1"))
        .await
        .expect("link should succeed");

    // then: each scene's announcements carry its count of real changes to its title and links
    let versions: Vec<(String, u64)> = super::told_after_creating(bench.enqueued().await)
        .into_iter()
        .map(|(_, payload)| {
            (
                payload["scene"].as_str().expect("a scene").to_owned(),
                payload["version"].as_u64().expect("a version"),
            )
        })
        .collect();
    assert_eq!(
        versions,
        vec![
            (id.to_string(), 1),
            (other.to_string(), 1),
            (id.to_string(), 2),
            (id.to_string(), 3),
            (id.to_string(), 4),
        ],
        "a scene's title and links count up, each scene on its own; its prose and what changed nothing do not"
    );
}

pub async fn announcing_a_word_count_enqueues_it_with_the_project_and_version_of_the_scene(
    bench: &impl Workbench,
) {
    // given: a scene
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: its word count is announced, as counted at prose version 3
    store
        .announce_word_count_as_of(id, 42, 3)
        .await
        .expect("announcing should succeed");

    // then: the count is told with the scene's project and the version it was counted at
    assert_eq!(
        super::told_after_creating(bench.enqueued().await),
        vec![(
            "scene.words-counted".to_owned(),
            json!({
                "scene": id.to_string(),
                "project": super::a_project().to_string(),
                "words": 42,
                "version": 3
            })
        )]
    );
}

pub async fn announcing_a_word_count_is_not_a_change_to_the_scene(bench: &impl Workbench) {
    // given: a scene
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: its word count is announced between two links
    store
        .link(id, &super::an_idea("idea_1"))
        .await
        .expect("link should succeed");
    store
        .announce_word_count(id, 42)
        .await
        .expect("announcing should succeed");
    store
        .link(id, &super::an_idea("idea_2"))
        .await
        .expect("link should succeed");

    // then: the links follow one another in its count of changes
    let versions: Vec<u64> = super::told(bench.enqueued().await)
        .into_iter()
        .filter(|(routing, _)| routing == "scene.idea-linked")
        .map(|(_, payload)| payload["version"].as_u64().expect("a version"))
        .collect();
    assert_eq!(
        versions,
        vec![1, 2],
        "a count is worked out from the text, so announcing it does not count the scene up"
    );
}

pub async fn deleting_a_scene_enqueues_a_message(bench: &impl Workbench) {
    // given: a scene
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: it is deleted
    store.delete(id).await.expect("delete should succeed");

    // then: its deletion is told with its project
    assert_eq!(
        super::told_after_creating(bench.enqueued().await),
        vec![(
            "scene.deleted".to_owned(),
            json!({ "scene": id.to_string(), "project": "project_1" })
        )],
        "a scene leaving takes its links with it, and tells so"
    );
}

pub async fn a_text_told_again_leaves_only_its_newest_of_those_published(bench: &impl Workbench) {
    // given: a scene whose text was told and published
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    let saying = |text: &str| {
        vec![Block::Paragraph(vec![Run::Text {
            text: text.to_owned(),
            marks: Marks::default(),
        }])]
    };
    store
        .announce_text(id, &saying("The loom stood"), 1)
        .await
        .expect("announcing should succeed");
    bench.enqueued().await;

    // when: its text is told again, and published
    store
        .announce_text(id, &saying("The loom stood silent."), 2)
        .await
        .expect("announcing should succeed");
    bench.enqueued().await;

    // then: of its text, only the newest is still kept beside what else it told
    assert_eq!(
        bench.kept_published().await,
        vec!["scene.created", "state.scene-text.changed"]
    );
}

pub async fn a_deleted_scene_keeps_nothing_it_published_but_its_deletion(bench: &impl Workbench) {
    // given: a scene whose text was told and published
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    store
        .announce_text(
            id,
            &[Block::Paragraph(vec![Run::Text {
                text: "The loom stood silent.".to_owned(),
                marks: Marks::default(),
            }])],
            1,
        )
        .await
        .expect("announcing should succeed");
    bench.enqueued().await;

    // when: it is deleted, and its deletion published
    store.delete(id).await.expect("delete should succeed");
    bench.enqueued().await;

    // then: of all it told, only its deletion is still kept
    assert_eq!(bench.kept_published().await, vec!["scene.deleted"]);
}

pub async fn a_refused_change_enqueues_nothing(bench: &impl Workbench) {
    // given: a scene never created
    let store = &bench.committing();
    let missing = super::an_id(1_000);

    // when: it is linked, unlinked and deleted
    let _ = store.link(missing, &super::an_idea("idea_1")).await;
    let _ = store.unlink(missing, &super::an_idea("idea_1")).await;
    let _ = store.delete(missing).await;

    // then: nothing is told
    assert!(
        bench.enqueued().await.is_empty(),
        "an message_for of something that did not happen sends the listener after a ghost"
    );
}

pub async fn writing_enqueues_nothing(bench: &impl Workbench) {
    // given: a scene
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: it is written in
    store
        .apply(id, &super::a_paragraph("The loom stood silent."))
        .await
        .expect("apply should succeed");
    // and: an idea is unlinked everywhere
    store
        .unlink_everywhere(&super::an_idea("idea_1"))
        .await
        .expect("unlinking everywhere should succeed");

    // then: nothing is told
    assert!(
        super::told_after_creating(bench.enqueued().await).is_empty(),
        "every keystroke is an edit, so text is announced by what is counted from it, not edit          by edit; and unlinking a discarded idea tells nothing, as the discard was told already"
    );
}

pub async fn creating_a_scene_is_announced_with_its_project(bench: &impl Workbench) {
    // given: a scene id
    let store = &bench.committing();
    let id = super::an_id(1_000);

    // when: a scene of it is created
    super::an_empty_scene(store, id).await;

    // then: its creation is told with its project
    assert_eq!(
        super::told(bench.enqueued().await),
        vec![(
            "scene.created".to_owned(),
            json!({ "scene": id.to_string(), "project": super::a_project().to_string() })
        )],
        "a listing kept apart from the store learns of a scene this way"
    );
}

pub async fn a_retitle_is_announced_with_its_title_and_version(bench: &impl Workbench) {
    // given: a scene
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: it is retitled
    store
        .retitle(id, &super::a_title("The loom"))
        .await
        .expect("retitle should succeed");

    // then: the retitle is told with its title and version
    assert_eq!(
        super::told_after_creating(bench.enqueued().await),
        vec![(
            "scene.retitled".to_owned(),
            json!({
                "scene": id.to_string(),
                "project": super::a_project().to_string(),
                "title": "The loom",
                "version": 1
            })
        )],
        "the version tells a late retitle from a newer one"
    );
}

pub async fn announcing_an_opening_enqueues_it_with_the_project_and_version_of_the_scene(
    bench: &impl Workbench,
) {
    // given: a scene
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: its opening is announced
    store
        .announce_opening(id, "The loom stood silent.", 3)
        .await
        .expect("announcing should succeed");

    // then: the opening is told with the scene's project and the version it was read at
    assert_eq!(
        super::told_after_creating(bench.enqueued().await),
        vec![(
            "scene.opening-changed".to_owned(),
            json!({
                "scene": id.to_string(),
                "project": super::a_project().to_string(),
                "opening": "The loom stood silent.",
                "version": 3
            })
        )]
    );
}

pub async fn announcing_the_images_enqueues_them_with_the_project_and_version_of_the_scene(
    bench: &impl Workbench,
) {
    // given: a scene
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;

    // when: the images it holds are announced
    store
        .announce_assets(
            id,
            &BTreeSet::from(["asset_loom".to_owned(), "asset_weft".to_owned()]),
            3,
        )
        .await
        .expect("announcing should succeed");

    // then: they are told with the scene's project and the version they were read at
    assert_eq!(
        super::told_after_creating(bench.enqueued().await),
        vec![(
            "scene.assets-changed".to_owned(),
            json!({
                "scene": id.to_string(),
                "project": super::a_project().to_string(),
                "assets": ["asset_loom", "asset_weft"],
                "version": 3
            })
        )]
    );
}

pub async fn announcing_the_images_of_a_missing_scene_is_not_found(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: its images are announced
    let error = store
        .announce_assets(missing, &BTreeSet::new(), 1)
        .await
        .expect_err("announcing should not find the scene");

    // then: it is not found
    assert!(
        matches!(&error, StoreError::NotFound(id) if *id == missing),
        "expected NotFound({missing}), got {error:?}"
    );
}

pub async fn announcing_the_text_enqueues_it_with_the_project_and_version_of_the_scene(
    bench: &impl Workbench,
) {
    // given: a scene
    let store = &bench.committing();
    let id = super::an_id(1_000);
    super::an_empty_scene(store, id).await;
    let blocks = vec![Block::Paragraph(vec![Run::Text {
        text: "The loom stood silent.".to_owned(),
        marks: Marks::default(),
    }])];

    // when: its text is announced
    store
        .announce_text(id, &blocks, 3)
        .await
        .expect("announcing should succeed");

    // then: it is told with the scene's project and the version it was read at
    assert_eq!(
        super::told_after_creating(bench.enqueued().await),
        vec![(
            "state.scene-text.changed".to_owned(),
            json!({
                "scene": id.to_string(),
                "project": super::a_project().to_string(),
                "blocks": format!("{blocks:?}"),
                "version": 3
            })
        )]
    );
}

pub async fn announcing_the_text_of_a_missing_scene_is_not_found(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: its text is announced
    let error = store
        .announce_text(missing, &[], 1)
        .await
        .expect_err("announcing should not find the scene");

    // then: it is not found
    assert!(
        matches!(&error, StoreError::NotFound(id) if *id == missing),
        "expected NotFound({missing}), got {error:?}"
    );
}

pub async fn announcing_an_opening_for_a_missing_scene_is_not_found(
    store: &Committing<'_, impl SceneStore>,
) {
    // given: a scene never created
    let missing = super::an_id(1_000);

    // when: its opening is announced
    let error = store
        .announce_opening(missing, "Nowhere.", 1)
        .await
        .expect_err("announcing should not find the scene");

    // then: it is not found
    assert!(
        matches!(&error, StoreError::NotFound(id) if *id == missing),
        "expected NotFound({missing}), got {error:?}"
    );
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone_and_told_to_nobody(
    bench: &impl Workbench,
) {
    // given: a stored scene
    let store = &bench.committing();
    let kept = super::an_id(1_000);
    store
        .create(&super::a_scene(kept, "The loom stood silent."))
        .await
        .expect("creating should succeed");
    let told_before = bench.enqueued().await.len();
    // and: a transaction that creates a scene and writes in, retitles and links the stored one
    let mut transaction = store.begun().await.expect("beginning should succeed");
    let uncommitted = store.uncommitted();
    uncommitted
        .create(
            &mut transaction,
            &super::a_scene(super::an_id(2_000), "Never was."),
        )
        .await
        .expect("creating should succeed");
    uncommitted
        .apply(&mut transaction, kept, &super::a_paragraph("Never said."))
        .await
        .expect("applying should succeed");
    uncommitted
        .retitle(&mut transaction, kept, &super::a_title("Never titled"))
        .await
        .expect("retitling should succeed");
    uncommitted
        .link(&mut transaction, kept, &super::an_idea("idea_1"))
        .await
        .expect("linking should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: the stored scene is as it was
    let scene = store.load(kept).await.expect("the kept scene is there");
    assert_eq!(scene.text(), "The loom stood silent.");
    assert!(scene.ideas().is_empty());
    // and: the created one is not there
    assert!(matches!(
        store.load(super::an_id(2_000)).await,
        Err(StoreError::NotFound(_))
    ));
    // and: nothing more is told
    assert_eq!(
        bench.enqueued().await.len(),
        told_before,
        "nothing written in a dropped transaction is told"
    );
}
