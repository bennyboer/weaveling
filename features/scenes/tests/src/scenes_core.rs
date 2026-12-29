use std::sync::Arc;

use authorizing::AllowingEverything;
use belongings::InMemoryBelongings;
use clock::FixedClock;
use eventsourcing::Agent;
use scenes_catalog::{InMemoryQuotationRestylingTasks, InMemorySceneCatalog};
use scenes_core::{FRAGMENT, Remembered, SceneStores, ScenesCore, ScenesError, StoreError};
use scenes_store::InMemorySceneStore;
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use trash_keeping::InMemoryTrash;
use yrs::{Doc, ReadTxn, StateVector, Transact, XmlElementPrelim, XmlFragment, XmlTextPrelim};

const A_PROJECT: &str = "project_1";

fn a_core() -> ScenesCore {
    a_core_with(Arc::new(FixedClock::new(clock::at(1_000))))
}

fn a_core_with(clock: Arc<FixedClock>) -> ScenesCore {
    let tombstones = InMemoryTombstones::new();
    ScenesCore::new(
        SceneStores {
            store: Arc::new(InMemorySceneStore::new()),
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: Arc::new(InMemorySceneCatalog::new(tombstones.clone())),
            tombstones: Arc::new(tombstones.clone()),
            tasks: Arc::new(InMemoryQuotationRestylingTasks::new()),
            trash: Arc::new(InMemoryTrash::new()),
        },
        Remembered {
            belongings: Arc::new(InMemoryBelongings::new(tombstones.clone())),
            projects: Arc::new(projects_support::InMemoryKnownProjects::new(
                tombstones.clone(),
            )),
            access: crate::kept::heard_of_nobody(),
        },
        Arc::new(AllowingEverything),
        clock,
    )
}

fn a_paragraph(saying: &str) -> Vec<u8> {
    let doc = Doc::new();
    let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
    {
        let mut txn = doc.transact_mut();
        let paragraph = fragment.insert(&mut txn, 0, XmlElementPrelim::empty("paragraph"));
        paragraph.insert(&mut txn, 0, XmlTextPrelim::new(saying));
    }

    doc.transact()
        .encode_state_as_update_v1(&StateVector::default())
}

#[tokio::test]
async fn a_new_scene_starts_empty_and_can_be_opened_again() {
    // given: scenes
    let scenes = a_core();

    // when: a scene is created
    let created = scenes
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    // and: opened again
    let opened = scenes
        .open(&created.id().to_string())
        .await
        .expect("should open");

    // then: it is the same scene, empty
    assert_eq!(opened.text(), "");
    assert_eq!(opened.id(), created.id());
}

#[tokio::test]
async fn a_scene_id_records_when_it_was_created() {
    // given: scenes at a known moment
    let clock = Arc::new(FixedClock::new(clock::at(1_700_000_000)));
    let scenes = a_core_with(clock);

    // when: a scene is created
    let scene = scenes
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");

    // then: its id carries that moment
    let (seconds, _) = scene
        .id()
        .as_uuid()
        .get_timestamp()
        .expect("a v7 id carries a timestamp")
        .to_unix();
    assert_eq!(seconds, 1_700_000_000);
}

#[tokio::test]
async fn two_scenes_created_at_the_same_moment_are_still_distinct() {
    // given: scenes on a clock that stands still
    let scenes = a_core();

    // when: two scenes are created
    let one = scenes
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let other = scenes
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");

    // then: their ids differ
    assert_ne!(one.id(), other.id());
}

#[tokio::test]
async fn writing_prose_is_visible_when_the_scene_is_opened_again() {
    // given: a scene
    let scenes = a_core();
    let scene = scenes
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let id = scene.id().to_string();

    // when: prose is written into it
    scenes
        .apply(&id, &a_paragraph("The loom stood silent."))
        .await
        .expect("should apply");

    // then: reopening it shows the prose
    let reopened = scenes.open(&id).await.expect("should open");
    assert_eq!(reopened.text(), "The loom stood silent.");
}

#[tokio::test]
async fn a_malformed_id_is_rejected_before_the_store_is_touched() {
    // given: scenes
    let scenes = a_core();

    // when: a scene is opened by a malformed id
    let error = scenes.open("weaveling").await.expect_err("should reject");

    // then: the id is rejected
    assert!(
        matches!(error, ScenesError::InvalidId(_)),
        "expected InvalidId, got {error:?}"
    );
}

#[tokio::test]
async fn opening_a_scene_that_was_never_created_is_not_found() {
    // given: the id of a scene that is not there
    let scenes = a_core();
    let never_created = scenes
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    scenes
        .trash(&never_created.id().to_string(), None, &Agent::Local)
        .await
        .expect("should trash");
    scenes
        .purge_now(&never_created.id().to_string(), &Agent::Local)
        .await
        .expect("should purge");

    // when: it is opened
    let error = scenes
        .open(&never_created.id().to_string())
        .await
        .expect_err("should not find it");

    // then: it is not found
    assert!(
        matches!(error, ScenesError::Store(StoreError::NotFound(_))),
        "expected NotFound, got {error:?}"
    );
}

#[tokio::test]
async fn a_deleted_scene_takes_its_prose_with_it() {
    // given: a scene with prose
    let scenes = a_core();
    let scene = scenes
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let id = scene.id().to_string();
    scenes
        .apply(&id, &a_paragraph("The loom stood silent."))
        .await
        .expect("should apply");

    // when: it is deleted and purged from the trash
    scenes
        .trash(&id, None, &Agent::Local)
        .await
        .expect("should trash");
    scenes
        .purge_now(&id, &Agent::Local)
        .await
        .expect("should purge");

    // then: it cannot be opened
    let error = scenes.open(&id).await.expect_err("should be gone");
    assert!(matches!(error, ScenesError::Store(StoreError::NotFound(_))));
}

#[tokio::test]
async fn an_unusable_update_leaves_the_prose_as_it_was() {
    // given: a scene with prose
    let scenes = a_core();
    let scene = scenes
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let id = scene.id().to_string();
    scenes
        .apply(&id, &a_paragraph("The loom stood silent."))
        .await
        .expect("should apply");

    // when: an unusable update is applied
    let error = scenes
        .apply(&id, &[255, 255, 255, 255])
        .await
        .expect_err("garbage should be refused");

    // then: it is refused
    assert!(matches!(error, ScenesError::Store(StoreError::Unusable(_))));
    // and: the prose is as it was
    let reopened = scenes.open(&id).await.expect("should still open");
    assert_eq!(reopened.text(), "The loom stood silent.");
}

#[tokio::test]
async fn a_scene_written_by_two_authors_holds_both_contributions() {
    // given: a scene
    let scenes = a_core();
    let scene = scenes
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let id = scene.id().to_string();

    // when: two authors each write into it
    scenes
        .apply(&id, &a_paragraph("Ada wrote this."))
        .await
        .expect("ada should write");
    scenes
        .apply(&id, &a_paragraph("Bo wrote this."))
        .await
        .expect("bo should write");

    // then: it holds both
    let reopened = scenes.open(&id).await.expect("should open");
    assert!(reopened.text().contains("Ada wrote this."));
    assert!(reopened.text().contains("Bo wrote this."));
}

#[tokio::test]
async fn an_edit_whose_commit_is_refused_is_not_kept() {
    // given: scenes whose commits go through
    let store = Arc::new(InMemorySceneStore::new());
    let tombstones = InMemoryTombstones::new();
    let committing = ScenesCore::new(
        SceneStores {
            store: store.clone(),
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: Arc::new(InMemorySceneCatalog::new(tombstones.clone())),
            tombstones: Arc::new(tombstones.clone()),
            tasks: Arc::new(InMemoryQuotationRestylingTasks::new()),
            trash: Arc::new(InMemoryTrash::new()),
        },
        Remembered {
            belongings: Arc::new(InMemoryBelongings::new(tombstones.clone())),
            projects: Arc::new(projects_support::InMemoryKnownProjects::new(
                tombstones.clone(),
            )),
            access: crate::kept::heard_of_nobody(),
        },
        Arc::new(AllowingEverything),
        Arc::new(FixedClock::new(clock::at(1_000))),
    );
    // and: the same scenes refusing every commit
    let tombstones = InMemoryTombstones::new();
    let refusing = ScenesCore::new(
        SceneStores {
            store,
            transactions: Arc::new(InMemoryTransactions::refusing_commits()),
            catalog: Arc::new(InMemorySceneCatalog::new(tombstones.clone())),
            tombstones: Arc::new(tombstones.clone()),
            tasks: Arc::new(InMemoryQuotationRestylingTasks::new()),
            trash: Arc::new(InMemoryTrash::new()),
        },
        Remembered {
            belongings: Arc::new(InMemoryBelongings::new(tombstones.clone())),
            projects: Arc::new(projects_support::InMemoryKnownProjects::new(
                tombstones.clone(),
            )),
            access: crate::kept::heard_of_nobody(),
        },
        Arc::new(AllowingEverything),
        Arc::new(FixedClock::new(clock::at(1_000))),
    );
    // and: a scene
    let scene = committing
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create")
        .id()
        .to_string();

    // when: an edit is made whose commit is refused
    let refused = refusing.apply(&scene, &a_paragraph("Never kept.")).await;

    // then: the edit fails
    assert!(matches!(refused, Err(ScenesError::Transaction(_))));
    // and: the scene is as it was
    assert_eq!(
        committing.open(&scene).await.expect("should open").text(),
        "",
        "an edit is kept only once its transaction commits"
    );
}
