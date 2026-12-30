use std::sync::Arc;

use chores::Chore;
use clock::FixedClock;
use messaging::FakePublisher;
use outbox::InMemoryOutbox;
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns, RebuildStores, Standing};
use scenes_catalog::InMemorySceneCatalog;
use scenes_core::{
    ProjectLink, Scene, SceneCatalog, SceneEntry, SceneId, SceneStore, SceneSummary, SceneTitle,
    ScenesCore,
};
use scenes_messaging::{SCENE_CATALOG, SCENE_CATALOG_SHAPE, SceneCatalogRebuild};
use scenes_store::InMemorySceneStore;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::{InMemoryTransactions, Transactions};

struct Bench {
    store: Arc<InMemorySceneStore>,
    catalog: Arc<InMemorySceneCatalog>,
    tombstones: InMemoryTombstones,
    transactions: Arc<InMemoryTransactions>,
    runs: Arc<InMemoryRebuildRuns>,
    scenes: ScenesCore,
}

fn a_bench() -> Bench {
    let tombstones = InMemoryTombstones::new();
    let store = Arc::new(InMemorySceneStore::new());
    let catalog = Arc::new(InMemorySceneCatalog::new(tombstones.clone()));
    let transactions = Arc::new(InMemoryTransactions::new());
    let scenes = crate::building::scenes()
        .tombstones(tombstones.clone())
        .store(store.clone())
        .catalog(catalog.clone())
        .transactions(transactions.clone())
        .built();

    Bench {
        store,
        catalog,
        tombstones,
        transactions,
        runs: Arc::new(InMemoryRebuildRuns::new()),
        scenes,
    }
}

fn a_project() -> ProjectLink {
    ProjectLink::from("project_1")
}

fn a_title(saying: &str) -> SceneTitle {
    SceneTitle::new(saying).expect("a plain title is fine")
}

impl Bench {
    async fn held(&self, made_at: i64, title: &str) -> SceneId {
        let id = SceneId::generate(clock::at(made_at));
        let mut transaction = self.transactions.begin().await.expect("beginning");
        self.store
            .create(
                &mut transaction,
                &Scene::empty(id, a_project()).titled(a_title(title)),
            )
            .await
            .expect("creating");
        transaction.finish().await.expect("finishing");

        id
    }

    async fn trashed(&self, id: SceneId) {
        let mut transaction = self.transactions.begin().await.expect("beginning");
        self.store
            .trash(&mut transaction, id, clock::at(1_000_000), None)
            .await
            .expect("trashing");
        transaction.finish().await.expect("finishing");
    }

    async fn catalogued(&self, id: SceneId, title: &str, version: u64) {
        let mut transaction = self.transactions.begin().await.expect("beginning");
        self.catalog
            .rewrite(
                &mut transaction,
                &SceneEntry {
                    id,
                    project: a_project(),
                    title: a_title(title),
                    opening: String::new(),
                    in_the_trash: false,
                    version,
                    prose_version: 0,
                },
            )
            .await
            .expect("cataloguing");
        transaction.finish().await.expect("finishing");
    }

    async fn rebuilt(&self) {
        let clock = Arc::new(FixedClock::new(clock::at(5_000)));
        RebuildLists::of(
            "rebuild-scene-lists",
            "scenes",
            vec![Arc::new(SceneCatalogRebuild::new(self.scenes.clone()))],
            RebuildStores {
                runs: self.runs.clone(),
                transactions: self.transactions.clone(),
                outbox: Arc::new(InMemoryOutbox::new(
                    Arc::new(FakePublisher::default()),
                    clock.clone(),
                )),
                clock,
            },
        )
        .carry_out()
        .await
        .expect("a round");
    }

    async fn listed(&self) -> Vec<SceneSummary> {
        self.catalog
            .in_project_after(&a_project(), None, 100)
            .await
            .expect("listing")
    }
}

fn summary(id: SceneId, title: &str) -> SceneSummary {
    SceneSummary {
        id,
        project: a_project(),
        title: a_title(title),
        opening: String::new(),
    }
}

#[tokio::test]
async fn a_rebuild_lists_what_the_store_holds_and_forgets_what_it_holds_no_longer() {
    // given: two scenes held, one listed under a garbled title, one never listed
    let bench = a_bench();
    let garbled = bench.held(1_000, "The loom").await;
    bench.catalogued(garbled, "Garbled", 0).await;
    let missing = bench.held(2_000, "The weft").await;
    // and: one held in the trash
    let trashed = bench.held(3_000, "The shuttle").await;
    bench.trashed(trashed).await;
    // and: one listed that the store holds no longer
    let stray = SceneId::generate(clock::at(4_000));
    bench.catalogued(stray, "Long gone", 1).await;

    // when: the scene catalog is rebuilt
    bench.rebuilt().await;

    // then: the scenes held and not in the trash are listed as held
    assert_eq!(
        bench.listed().await,
        vec![summary(garbled, "The loom"), summary(missing, "The weft")]
    );
    // and: the stray is forgotten, its tombstone laid
    assert!(
        bench
            .tombstones
            .is_laid(None, "scene", &stray.to_string())
            .await
            .expect("asking")
    );
    // and: the catalog is of the shape wanted now
    let run = bench
        .runs
        .run_of(SCENE_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.shape_kept, Some(SCENE_CATALOG_SHAPE));
    assert_eq!(run.rebuild.failures, 0);
}
