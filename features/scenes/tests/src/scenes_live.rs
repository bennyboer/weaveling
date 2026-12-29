use std::sync::Arc;

use authorizing::AllowingEverything;
use axum_test::TestServer;
use belongings::InMemoryBelongings;
use clock::FixedClock;
use eventsourcing::Agent;
use live::Broadcaster;
use live::testing::Subscriber;
use scenes_catalog::{InMemoryQuotationRestylingTasks, InMemorySceneCatalog};
use scenes_core::{
    ProjectLink, Remembered, SceneCatalog, SceneId, SceneStores, SceneTitle, ScenesCore,
};
use scenes_rest::TellingScenes;
use scenes_store::InMemorySceneStore;
use serde_json::{Value, json};
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};
use trash_keeping::InMemoryTrash;

use crate::committed::Committed;

struct ScenesFollowed {
    catalog: TellingScenes,
    socket: Subscriber,
    _server: TestServer,
}

async fn scenes_followed(project: &str) -> ScenesFollowed {
    let broadcaster = Broadcaster::new();
    let tombstones = InMemoryTombstones::new();
    let catalog = TellingScenes::around(
        Arc::new(InMemorySceneCatalog::new(tombstones.clone())),
        live::Teller::new(broadcaster.clone()),
    );
    let scenes = ScenesCore::new(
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
        Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
    );
    let server = TestServer::builder().http_transport().build(
        live::live_socket(live::Topics::of(vec![scenes_rest::scenes_topic(
            scenes,
            broadcaster,
        )]))
        .served_as(Agent::Local),
    );
    let mut socket = Subscriber::on(&server).await;
    socket
        .subscribe("scenes", "scenes", &[("project", project)])
        .await;

    ScenesFollowed {
        catalog,
        socket,
        _server: server,
    }
}

fn a_scene(made_at: i64) -> SceneId {
    SceneId::generate(OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(made_at))
}

async fn told(socket: &mut Subscriber) -> Value {
    socket.frame().await
}

async fn retitled(catalog: &TellingScenes, id: SceneId, title: &str, version: u64) {
    catalog
        .retitle_committed(
            id,
            &ProjectLink::from("project_1"),
            &SceneTitle::new(title).expect("a plain title"),
            version,
        )
        .await
        .expect("retitling should succeed");
}

#[tokio::test]
async fn whoever_follows_the_scenes_of_a_project_is_told_each_scene_as_it_is_kept() {
    // given: a project's scenes followed
    let mut followed = scenes_followed("project_1").await;
    let id = a_scene(1_000);

    // when: a scene of it is kept
    followed
        .catalog
        .remember_committed(id, &ProjectLink::from("project_1"))
        .await
        .expect("remembering should succeed");
    let made = told(&mut followed.socket).await;
    // and: retitled
    retitled(&followed.catalog, id, "The loom", 1).await;
    let named = told(&mut followed.socket).await;
    // and: given an opening
    followed
        .catalog
        .note_opening_committed(id, &ProjectLink::from("project_1"), "Once there was", 1)
        .await
        .expect("noting should succeed");
    let opened = told(&mut followed.socket).await;

    // then: the follower is told the scene each time, as it then stands
    assert_eq!(made["of"], id.to_string());
    assert_eq!(
        named["event"],
        json!({ "id": id.to_string(), "project": "project_1", "title": "The loom", "opening": "" })
    );
    assert_eq!(opened["event"]["opening"], "Once there was");
    assert_eq!(opened["event"]["title"], "The loom");
    assert!(opened["version"].as_u64() > named["version"].as_u64());
}

#[tokio::test]
async fn a_late_retitle_is_told_as_the_title_that_is_kept() {
    // given: a followed scene retitled
    let mut followed = scenes_followed("project_1").await;
    let id = a_scene(1_000);
    retitled(&followed.catalog, id, "The loom, again", 2).await;
    told(&mut followed.socket).await;

    // when: an older retitle arrives late
    retitled(&followed.catalog, id, "The loom", 1).await;

    // then: the follower is told the newer title
    assert_eq!(
        told(&mut followed.socket).await["event"]["title"],
        "The loom, again"
    );
}

#[tokio::test]
async fn a_forgotten_scene_and_one_of_another_project_tell_nothing() {
    // given: a project's scenes followed
    let mut followed = scenes_followed("project_1").await;
    // and: a forgotten scene of it, its going told
    let gone = a_scene(1_000);
    followed
        .catalog
        .forget_committed(
            gone,
            &ProjectLink::from("project_1"),
            OffsetDateTime::UNIX_EPOCH,
        )
        .await
        .expect("forgetting should succeed");
    assert_eq!(
        told(&mut followed.socket).await["event"]["gone"],
        gone.to_string()
    );
    let theirs = a_scene(2_000);
    let mine = a_scene(3_000);

    // when: the forgotten scene is retitled
    retitled(&followed.catalog, gone, "Gone", 1).await;
    // and: another project's scene is kept
    followed
        .catalog
        .remember_committed(theirs, &ProjectLink::from("project_2"))
        .await
        .expect("remembering should succeed");
    // and: a scene of the followed project is retitled
    retitled(&followed.catalog, mine, "Mine", 1).await;

    // then: only the followed project's scene is told
    assert_eq!(
        told(&mut followed.socket).await["of"],
        mine.to_string(),
        "the first thing told is the followed project's scene that is still there"
    );
}

#[tokio::test]
async fn a_scene_catalogued_in_a_transaction_that_is_dropped_tells_nobody() {
    // given: a project's scenes followed
    let mut followed = scenes_followed("project_1").await;
    // and: a scene of it catalogued in an open transaction
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    followed
        .catalog
        .remember(
            &mut transaction,
            a_scene(1_000),
            &ProjectLink::from("project_1"),
        )
        .await
        .expect("remembering should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: nobody is told
    assert!(followed.socket.silent().await);
}

#[tokio::test]
async fn whoever_follows_the_scenes_of_a_project_is_told_a_scene_once_it_is_deleted() {
    // given: a project's scenes followed
    let mut followed = scenes_followed("project_1").await;
    // and: a scene of it kept
    let id = a_scene(1_000);
    followed
        .catalog
        .remember_committed(id, &ProjectLink::from("project_1"))
        .await
        .expect("remembering should succeed");
    let made = told(&mut followed.socket).await;

    // when: the scene is forgotten, as it is deleted
    followed
        .catalog
        .forget_committed(
            id,
            &ProjectLink::from("project_1"),
            OffsetDateTime::UNIX_EPOCH,
        )
        .await
        .expect("forgetting should succeed");
    let gone = told(&mut followed.socket).await;

    // then: the follower is told it is gone, in a frame of the scene
    assert_eq!(gone["of"], id.to_string());
    assert_eq!(
        gone["event"],
        json!({ "gone": id.to_string(), "project": "project_1" })
    );
    // and: after what was told of it before
    assert!(gone["version"].as_u64() > made["version"].as_u64());
}

#[tokio::test]
async fn a_scene_put_into_the_trash_is_told_gone_and_once_restored_told_as_it_stands() {
    // given: a project's scenes followed
    let mut followed = scenes_followed("project_1").await;
    // and: a scene of it named
    let id = a_scene(1_000);
    retitled(&followed.catalog, id, "The loom", 1).await;
    told(&mut followed.socket).await;

    // when: the scene goes into the trash
    followed
        .catalog
        .note_trashing_committed(id, &ProjectLink::from("project_1"), true, 2)
        .await
        .expect("noting should succeed");
    let trashed = told(&mut followed.socket).await;
    // and: is restored
    followed
        .catalog
        .note_trashing_committed(id, &ProjectLink::from("project_1"), false, 3)
        .await
        .expect("noting should succeed");
    let restored = told(&mut followed.socket).await;

    // then: the follower is told it is gone while it lies in the trash
    assert_eq!(
        trashed["event"],
        json!({ "gone": id.to_string(), "project": "project_1" })
    );
    // and: told it as it stands once it is back
    assert_eq!(
        restored["event"],
        json!({ "id": id.to_string(), "project": "project_1", "title": "The loom", "opening": "" })
    );
}

#[tokio::test]
async fn a_scene_forgotten_in_a_transaction_that_is_dropped_tells_nobody() {
    // given: a project's scenes followed
    let mut followed = scenes_followed("project_1").await;
    // and: a scene of it kept
    let id = a_scene(1_000);
    followed
        .catalog
        .remember_committed(id, &ProjectLink::from("project_1"))
        .await
        .expect("remembering should succeed");
    told(&mut followed.socket).await;
    // and: forgotten in an open transaction
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    followed
        .catalog
        .forget(
            &mut transaction,
            id,
            &ProjectLink::from("project_1"),
            OffsetDateTime::UNIX_EPOCH,
        )
        .await
        .expect("forgetting should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: nobody is told
    assert!(followed.socket.silent().await);
}
