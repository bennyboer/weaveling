use std::sync::Arc;

use async_trait::async_trait;
use clock::FixedClock;
use messaging::{FakePublisher, Message};
use outbox::{Outbox, SqliteOutbox};
use scenes_core::{Scene, SceneId, SceneStore, StoreError};
use sqlx::{Row, SqlitePool};
use test_harness::SqliteFixture;
use tokio::task::JoinSet;
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::SqliteSceneStore;
use crate::suite;
use crate::suite::{Tables, Workbench};

struct OnSqlite {
    fixture: SqliteFixture,
    pool: SqlitePool,
    transactions: SqliteTransactions,
    store: SqliteSceneStore,
    heard: Arc<FakePublisher>,
}

struct Compacting(OnSqlite);

fn a_clock() -> Arc<FixedClock> {
    Arc::new(FixedClock::new(clock::at(2_000)))
}

fn enqueuing(store: SqliteSceneStore) -> SqliteSceneStore {
    store.enqueuing(a_clock(), suite::message_for)
}

async fn relayed(pool: &SqlitePool, heard: &Arc<FakePublisher>) -> Vec<Message> {
    SqliteOutbox::new(pool.clone(), heard.clone(), a_clock())
        .deliver(100)
        .await
        .expect("the outbox should deliver");

    heard.heard()
}

/// The routing keys of the published messages the outbox still keeps, in the order they were written.
async fn kept_published(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT routing_key FROM outbox WHERE published_at IS NOT NULL ORDER BY entry",
    )
    .fetch_all(pool)
    .await
    .expect("reading the outbox should succeed")
}

async fn a_migrated_schema() -> (SqliteFixture, SqlitePool) {
    let fixture = SqliteFixture::setup();
    let pool = fixture.create_database("scenes").await;
    outbox::sqlite::migrations()
        .run(&pool)
        .await
        .expect("the outbox should lay down in an empty file");
    sqlite::migrations()
        .run(&pool)
        .await
        .expect("the scene schema should lay down in an empty file");

    (fixture, pool)
}

#[async_trait]
impl Workbench for OnSqlite {
    type Store = SqliteSceneStore;

    async fn setup() -> Self {
        let (fixture, pool) = a_migrated_schema().await;

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            store: enqueuing(SqliteSceneStore::new(pool.clone())),
            pool,
            heard: Arc::new(FakePublisher::default()),
        }
    }

    fn store(&self) -> &Self::Store {
        &self.store
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.transactions
    }

    async fn enqueued(&self) -> Vec<Message> {
        relayed(&self.pool, &self.heard).await
    }

    async fn kept_published(&self) -> Vec<String> {
        crate::sqlite_tests::kept_published(&self.pool).await
    }

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

#[async_trait]
impl Workbench for Compacting {
    type Store = SqliteSceneStore;

    async fn setup() -> Self {
        let (fixture, pool) = a_migrated_schema().await;

        Self(OnSqlite {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            store: enqueuing(SqliteSceneStore::compacting_after(pool.clone(), 1)),
            pool,
            heard: Arc::new(FakePublisher::default()),
        })
    }

    fn store(&self) -> &Self::Store {
        &self.0.store
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.0.transactions
    }

    async fn enqueued(&self) -> Vec<Message> {
        relayed(&self.0.pool, &self.0.heard).await
    }

    async fn kept_published(&self) -> Vec<String> {
        crate::sqlite_tests::kept_published(&self.0.pool).await
    }

    async fn cleanup(self) {
        self.0.cleanup().await;
    }
}

#[async_trait]
impl Tables for OnSqlite {
    fn on_the_same_tables(&self, compacting_after: i64) -> SqliteSceneStore {
        SqliteSceneStore::compacting_after(self.pool.clone(), compacting_after)
    }

    async fn compact(&self, id: SceneId) -> Result<bool, StoreError> {
        self.store.compact(id).await
    }

    async fn rows(&self) -> Vec<bool> {
        sqlx::query_scalar("SELECT is_snapshot FROM scene_updates ORDER BY seq")
            .fetch_all(&self.pool)
            .await
            .expect("reading the parts should succeed")
    }

    async fn count(&self, query: &'static str) -> i64 {
        sqlx::query_scalar(query)
            .fetch_one(&self.pool)
            .await
            .expect("counting should succeed")
    }
}

mod appending {
    crate::suite::conformance_tests!(super::OnSqlite);
}

mod tables {
    crate::suite::table_tests!(super::OnSqlite);
}

mod compacting {
    crate::suite::conformance_tests!(super::Compacting);
}

#[tokio::test]
async fn walking_a_project_comes_out_of_the_index() {
    // given: a store
    let bench = OnSqlite::setup().await;

    // when: walking one project after a cursor is planned
    let plan: Vec<String> = sqlx::query(
        "EXPLAIN QUERY PLAN
         SELECT scene
         FROM scenes
         WHERE project = ?1 AND scene > ?2
         ORDER BY scene
         LIMIT ?3",
    )
    .bind("project_3")
    .bind("scene_0000000000000000100")
    .bind(100_i64)
    .fetch_all(&bench.pool)
    .await
    .expect("explaining should succeed")
    .iter()
    .map(|step| step.get::<String, _>("detail"))
    .collect();
    let plan = plan.join(
        "
",
    );

    // then: the walk comes out of the project's index
    assert!(
        plan.contains("USING COVERING INDEX scenes_by_project")
            || plan.contains("USING INDEX scenes_by_project"),
        "deleting a project sweeps its prose one batch at a time, so the batch must come out of the index: {plan}"
    );
    // and: never from a scan or a sort
    assert!(
        !plan.contains("SCAN scenes") && !plan.contains("TEMP B-TREE"),
        "a scan or a sort here is silent; the sweep keeps working and only gets slower: {plan}"
    );

    bench.cleanup().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_written_while_its_scene_is_compacted_is_never_lost() {
    // given: a stored scene in a store that compacts after two updates
    let (fixture, pool) = a_migrated_schema().await;
    let transactions = Arc::new(SqliteTransactions::new(pool.clone()));
    let store = Arc::new(SqliteSceneStore::compacting_after(pool, 2));
    let id = suite::an_id(1_000);
    let mut transaction = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    store
        .create(&mut transaction, &Scene::empty(id, suite::a_project()))
        .await
        .expect("creating should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: it is edited and compacted at once, again and again
    let mut writing = JoinSet::new();
    for nth in 0..200 {
        let (store, transactions) = (store.clone(), transactions.clone());
        writing.spawn(async move {
            let mut transaction = transactions
                .begin()
                .await
                .expect("beginning should succeed");
            store
                .apply(
                    &mut transaction,
                    id,
                    &suite::a_paragraph(&format!("[{nth}]")),
                )
                .await?;
            transaction
                .finish()
                .await
                .expect("finishing should succeed");
            Ok(())
        });
    }
    for _ in 0..50 {
        let store = store.clone();
        writing.spawn(async move { store.compact(id).await.map(|_| ()) });
    }
    while let Some(written) = writing.join_next().await {
        written
            .expect("writing should not panic")
            .expect("writing should succeed");
    }

    // then: every edit is in its prose
    let text = store.load(id).await.expect("loading should succeed").text();
    let lost: Vec<usize> = (0..200)
        .filter(|nth| !text.contains(&format!("[{nth}]")))
        .collect();
    assert!(
        lost.is_empty(),
        "edits written while the scene was compacted were lost: {lost:?}"
    );
    fixture.cleanup().await;
}
