use std::fmt::Debug;
use std::sync::Arc;

use authorizing::AllowingEverything;
use belongings::InMemoryBelongings;
use clock::{Clock, FixedClock};
use eventsourcing::Agent;
use projects_support::InMemoryKnownProjects;
use scenes_catalog::{InMemoryQuotationRestylingTasks, InMemorySceneCatalog};
use scenes_core::{KIND, Remembered, SceneStores, ScenesCore, ScenesError, StoreError};
use scenes_store::InMemorySceneStore;
use time::{Duration, OffsetDateTime};
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use trash_keeping::{InMemoryTrash, KEPT_IN_THE_TRASH_FOR, Purge, Trash, Trashed};

const A_PROJECT: &str = "project_1";

struct Bench {
    scenes: ScenesCore,
    trash: Arc<InMemoryTrash>,
    clock: Arc<FixedClock>,
}

fn bench() -> Bench {
    let clock = Arc::new(FixedClock::new(clock::at(1_000)));
    let trash = Arc::new(InMemoryTrash::new());
    let tombstones = InMemoryTombstones::new();
    let scenes = ScenesCore::new(
        SceneStores {
            store: Arc::new(InMemorySceneStore::new()),
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: Arc::new(InMemorySceneCatalog::new(tombstones.clone())),
            tombstones: Arc::new(tombstones.clone()),
            tasks: Arc::new(InMemoryQuotationRestylingTasks::new()),
            trash: trash.clone(),
        },
        Remembered {
            belongings: Arc::new(InMemoryBelongings::new(tombstones.clone())),
            projects: Arc::new(InMemoryKnownProjects::new(tombstones.clone())),
            access: crate::kept::heard_of_nobody(),
        },
        Arc::new(AllowingEverything),
        clock.clone(),
    );

    Bench {
        scenes,
        trash,
        clock,
    }
}

fn refused_as<T: Debug>(outcome: Result<T, ScenesError>, expected: fn(&ScenesError) -> bool) {
    match outcome {
        Err(refusal) if expected(&refusal) => {}
        other => panic!("expected another refusal, got {other:?}"),
    }
}

fn in_the_trash(refusal: &ScenesError) -> bool {
    matches!(refusal, ScenesError::Trashed)
}

fn not_in_the_trash(refusal: &ScenesError) -> bool {
    matches!(refusal, ScenesError::NotTrashed)
}

fn not_found(refusal: &ScenesError) -> bool {
    matches!(refusal, ScenesError::Store(StoreError::NotFound(_)))
}

fn a_scene_named(id: &str) -> Trashed {
    Trashed {
        kind: KIND.to_owned(),
        id: id.to_owned(),
    }
}

impl Bench {
    async fn a_scene(&self) -> String {
        self.scenes
            .create(A_PROJECT, &Agent::Local)
            .await
            .expect("creating should succeed")
            .id()
            .to_string()
    }

    async fn trashed(&self, id: &str) {
        self.scenes
            .trash(id, None, &Agent::Local)
            .await
            .expect("trashing should succeed");
    }

    async fn restored(&self, id: &str) {
        self.scenes
            .restore(id, &Agent::Local)
            .await
            .expect("restoring should succeed");
    }

    async fn due_at(&self, at: OffsetDateTime) -> Vec<Trashed> {
        self.trash
            .due(at, 1_000)
            .await
            .expect("asking the trash should succeed")
    }

    /// Asserts that the trash holds just the scene, due at the time given and not a moment before.
    async fn assert_holds_just(&self, id: &str, until: OffsetDateTime) {
        assert_eq!(self.due_at(until - Duration::seconds(1)).await, []);
        assert_eq!(self.due_at(until).await, [a_scene_named(id)]);
    }

    async fn assert_empty(&self) {
        assert_eq!(
            self.due_at(self.clock.now() + Duration::days(400)).await,
            []
        );
    }
}

#[tokio::test]
async fn a_deleted_scene_goes_into_the_trash_for_thirty_days() {
    // given: a scene
    let bench = bench();
    let id = bench.a_scene().await;

    // when: it is deleted
    bench.trashed(&id).await;

    // then: it lies in the trash, due once thirty days are over
    bench
        .assert_holds_just(&id, bench.clock.now() + KEPT_IN_THE_TRASH_FOR)
        .await;
}

#[tokio::test]
async fn a_scene_in_the_trash_is_neither_read_nor_changed_nor_written_in() {
    // given: a scene in the trash
    let bench = bench();
    let id = bench.a_scene().await;
    bench.trashed(&id).await;

    // then: reading it is refused as in the trash
    refused_as(bench.scenes.read(&id, &Agent::Local).await, in_the_trash);
    // and: so is retitling it
    refused_as(
        bench
            .scenes
            .retitle(&id, "Too late", None, &Agent::Local)
            .await,
        in_the_trash,
    );
    // and: it is not there to be written in live
    refused_as(bench.scenes.open(&id).await, not_found);
    refused_as(bench.scenes.apply(&id, &[0, 0]).await, not_found);
    // and: no idea is linked to it or unlinked from it
    refused_as(
        bench.scenes.link(&id, "idea_1", None, &Agent::Local).await,
        in_the_trash,
    );
    refused_as(
        bench
            .scenes
            .unlink(&id, "idea_1", None, &Agent::Local)
            .await,
        in_the_trash,
    );
}

#[tokio::test]
async fn deleting_a_scene_twice_keeps_it_until_the_first_time_was_over() {
    // given: a scene deleted
    let bench = bench();
    let id = bench.a_scene().await;
    bench.trashed(&id).await;
    let until = bench.clock.now() + KEPT_IN_THE_TRASH_FOR;

    // when: it is deleted again a day later
    bench.clock.set(bench.clock.now() + Duration::days(1));
    bench.trashed(&id).await;

    // then: it stays until the first time was over
    bench.assert_holds_just(&id, until).await;
}

#[tokio::test]
async fn a_restored_scene_leaves_the_trash_and_takes_changes_again() {
    // given: a scene in the trash
    let bench = bench();
    let id = bench.a_scene().await;
    bench.trashed(&id).await;

    // when: it is restored
    bench.restored(&id).await;

    // then: the trash is empty
    bench.assert_empty().await;
    // and: it retitles again
    let retitled = bench
        .scenes
        .retitle(&id, "The Silent Loom", None, &Agent::Local)
        .await
        .expect("retitling should succeed");
    assert_eq!(retitled.state.title().as_str(), "The Silent Loom");
    // and: it opens to be written in again
    bench
        .scenes
        .open(&id)
        .await
        .expect("opening should succeed");
}

#[tokio::test]
async fn a_scene_not_in_the_trash_can_neither_be_restored_nor_purged_at_once() {
    // given: a scene not in the trash
    let bench = bench();
    let id = bench.a_scene().await;

    // then: restoring it is refused
    refused_as(
        bench.scenes.restore(&id, &Agent::Local).await,
        not_in_the_trash,
    );
    // and: so is purging it
    refused_as(
        bench.scenes.purge_now(&id, &Agent::Local).await,
        not_in_the_trash,
    );
}

#[tokio::test]
async fn a_scene_is_deleted_only_from_the_version_its_author_saw() {
    // given: a scene retitled since its author saw it
    let bench = bench();
    let id = bench.a_scene().await;
    let seen = bench
        .scenes
        .read(&id, &Agent::Local)
        .await
        .expect("reading should succeed")
        .version;
    bench
        .scenes
        .retitle(&id, "Changed meanwhile", None, &Agent::Local)
        .await
        .expect("retitling should succeed");

    // when: it is deleted from the version seen
    let deleted = bench.scenes.trash(&id, Some(seen), &Agent::Local).await;

    // then: the deleting is refused
    assert!(
        matches!(deleted, Err(ScenesError::Outdated { .. })),
        "expected Outdated, got {deleted:?}"
    );
    // and: nothing went into the trash
    bench.assert_empty().await;
}

#[tokio::test]
async fn a_scene_purged_from_the_trash_is_deleted_for_good() {
    // given: a scene in the trash
    let bench = bench();
    let id = bench.a_scene().await;
    bench.trashed(&id).await;

    // when: it is purged at once
    bench
        .scenes
        .purge_now(&id, &Agent::Local)
        .await
        .expect("purging should succeed");

    // then: it has left the trash
    bench.assert_empty().await;
    // and: it can no longer be restored
    refused_as(bench.scenes.restore(&id, &Agent::Local).await, not_found);
}

#[tokio::test]
async fn a_scene_due_is_purged_and_one_already_swept_or_restored_counts_as_done() {
    // given: a scene in the trash
    let bench = bench();
    let due = bench.a_scene().await;
    bench.trashed(&due).await;
    // and: one restored meanwhile
    let restored = bench.a_scene().await;
    bench.trashed(&restored).await;
    bench.restored(&restored).await;
    // and: one whose id is no longer there
    let swept = bench.a_scene().await;
    bench.trashed(&swept).await;
    bench
        .scenes
        .purge_now(&swept, &Agent::Local)
        .await
        .expect("purging should succeed");

    // when: their time is over, and each is purged
    bench.clock.set(bench.clock.now() + KEPT_IN_THE_TRASH_FOR);
    for id in [&due, &swept, &restored] {
        bench
            .scenes
            .purge(id)
            .await
            .expect("purging should succeed");
    }

    // then: the trash is empty
    bench.assert_empty().await;
    // and: the one due is deleted
    refused_as(bench.scenes.open(&due).await, not_found);
    // and: the one restored is left alone
    bench
        .scenes
        .read(&restored, &Agent::Local)
        .await
        .expect("a restored scene stays");
}

#[tokio::test]
async fn a_scene_put_into_the_trash_again_after_it_fell_due_is_not_purged() {
    // given: a scene whose time in the trash is over
    let bench = bench();
    let id = bench.a_scene().await;
    bench.trashed(&id).await;
    bench.clock.set(bench.clock.now() + KEPT_IN_THE_TRASH_FOR);
    // and: restored and put into the trash again before the chore came to it
    bench.restored(&id).await;
    bench.trashed(&id).await;

    // when: the chore purges it, as it was due when the chore looked
    bench
        .scenes
        .purge(&id)
        .await
        .expect("purging should succeed");

    // then: it stays in the trash until its new time is over
    bench
        .assert_holds_just(&id, bench.clock.now() + KEPT_IN_THE_TRASH_FOR)
        .await;
    refused_as(bench.scenes.open(&id).await, not_found);
    bench
        .scenes
        .restore(&id, &Agent::Local)
        .await
        .expect("it can still be restored");
}

#[tokio::test]
async fn sweeping_a_project_takes_its_scenes_out_of_the_trash() {
    // given: a scene in the trash, and one not
    let bench = bench();
    let trashed = bench.a_scene().await;
    bench.trashed(&trashed).await;
    let kept = bench.a_scene().await;

    // when: the project is swept
    let swept = bench
        .scenes
        .sweep(A_PROJECT, None, 10)
        .await
        .expect("sweeping should succeed");

    // then: both are deleted
    assert_eq!(swept.len(), 2);
    refused_as(bench.scenes.open(&kept).await, not_found);
    // and: the trash is empty
    bench.assert_empty().await;
}

#[tokio::test]
async fn the_scenes_purge_refuses_a_kind_the_scenes_do_not_keep() {
    // given: the scenes' core
    let bench = bench();

    // when: something of another kind falls due to it
    let purged = bench
        .scenes
        .purge_due(&Trashed {
            kind: "idea".to_owned(),
            id: "idea_1".to_owned(),
        })
        .await;

    // then: it is refused
    assert!(
        purged.is_err(),
        "a feature purges only what its own trash keeps"
    );
}
