use std::sync::Arc;
use std::time::{Duration, Instant};

use axum_test::TestServer;
use clock::{Clock, SystemClock};
use eventsourcing::{Agent, AggregateId, EventStore};
use messaging::{FakePublisher, Listener};
use outbox::Outbox;
use outline_contract::{AttachRequest, AttachmentDTO};
use outline_core::{
    Attachment, CatalogError, OutlineCatalog, OutlineEvent, OutlineId, OutlinesCore, SceneLink,
    SectionTitle,
};
use outline_wiring::{OutlineFeature, Ports};
use test_harness::SqliteFixture;
use transactions::{InMemoryTransactions, Transactions};
use wiring::{Context, Feature, Messaging, Secrets};

const SIZES: [usize; 3] = [1_000, 2_500, 5_000];
const SAMPLES: usize = 9;
const SPAN: usize = 100;
const CHAPTER: usize = 50;

struct Bench {
    outlines: OutlinesCore,
    events: Arc<dyn EventStore<OutlineEvent>>,
    catalog: Arc<dyn OutlineCatalog>,
    outbox: Arc<dyn Outbox>,
    heard: Arc<FakePublisher>,
    indexer: Arc<dyn Listener>,
    server: TestServer,
    outline: OutlineId,
    section: String,
    attached: usize,
}

fn median(mut taken: Vec<Duration>) -> Duration {
    taken.sort();
    taken[taken.len() / 2]
}

fn ms(taken: Duration) -> String {
    format!("{:.1}", taken.as_secs_f64() * 1_000.0)
}

fn a_context_telling(heard: &Arc<FakePublisher>) -> Context {
    Context {
        with_accounts: false,
        clock: Arc::new(SystemClock) as Arc<dyn Clock>,
        messaging: Messaging::in_process(heard.clone()),
        secrets: Secrets::drawn(),
    }
}

async fn timed<T>(work: impl IntoFuture<Output = T>) -> (T, Duration) {
    let began = Instant::now();
    let done = work.await;

    (done, began.elapsed())
}

impl Bench {
    async fn on(ports: Ports, heard: Arc<FakePublisher>) -> Self {
        let context = a_context_telling(&heard);
        let wired = outline_wiring::wire(&ports, &context);
        let outlines = outline_wiring::core(&ports, &context);
        let indexer = wired
            .listeners
            .iter()
            .find(|listener| listener.named().to_string() == "index-attachments")
            .cloned()
            .expect("the outline indexes its attachments");
        let opened = outlines
            .open("project_bench", &Agent::Local)
            .await
            .expect("an outline opens");
        let section = outlines
            .add(
                &opened.id.to_string(),
                None,
                None,
                SectionTitle::new("Part One").expect("a plain title"),
                None,
                &Agent::Local,
            )
            .await
            .expect("a section is added")
            .section;

        Self {
            server: TestServer::new(wired.routes.served_as(Agent::Local)),
            outlines,
            events: ports.events.clone(),
            catalog: ports.catalog.clone(),
            outbox: ports.outbox.clone(),
            heard,
            indexer,
            outline: opened.id,
            section: section.to_string(),
            attached: 0,
        }
    }

    async fn next_scene(&mut self) -> String {
        if self.attached > 0 && self.attached.is_multiple_of(CHAPTER) {
            self.section = self
                .outlines
                .add(
                    &self.outline.to_string(),
                    None,
                    Some(self.section.parse().expect("a section id")),
                    SectionTitle::new("Chapter").expect("a plain title"),
                    None,
                    &Agent::Local,
                )
                .await
                .expect("a chapter is added")
                .section
                .to_string();
        }
        self.attached += 1;

        format!("scene_bench{:010}", self.attached)
    }

    async fn attach_one(&mut self) -> Duration {
        let scene = self.next_scene().await;
        let (attached, taken) = timed(self.outlines.attach(
            &self.outline.to_string(),
            Attachment::Scene(SceneLink::from(scene)),
            self.section.parse().expect("a section id"),
            None,
            None,
            &Agent::Local,
        ))
        .await;
        attached.expect("attaching should succeed");

        taken
    }

    async fn grow_to(&mut self, size: usize) {
        while self.attached < size {
            self.attach_one().await;
        }
    }

    async fn measured(&mut self, size: usize) -> String {
        let key = AggregateId::from(&self.outline);
        let mut loading = Vec::new();
        let mut snapshot_reading = Vec::new();
        for _ in 0..SAMPLES {
            loading.push(
                timed(self.outlines.read(&self.outline.to_string(), &Agent::Local))
                    .await
                    .1,
            );
            snapshot_reading.push(
                timed(self.events.latest_snapshot(None, &key, outline_core::KIND))
                    .await
                    .1,
            );
        }

        let mut attaching = Vec::new();
        for _ in 0..SPAN {
            attaching.push(self.attach_one().await);
        }
        let slowest = attaching.iter().max().copied().unwrap_or_default();

        let held = self
            .outlines
            .read(&self.outline.to_string(), &Agent::Local)
            .await
            .expect("the outline loads")
            .state
            .attachments();
        let mut rewriting = Vec::new();
        for version in 1..=SAMPLES as u64 {
            let (rewritten, taken) = timed(async {
                let mut transaction = InMemoryTransactions::new()
                    .begin()
                    .await
                    .expect("beginning should succeed");
                self.catalog
                    .holds(&mut transaction, self.outline, version, &held)
                    .await?;
                transaction
                    .finish()
                    .await
                    .expect("finishing should succeed");
                Ok::<_, CatalogError>(())
            })
            .await;
            rewritten.expect("the index is rewritten");
            rewriting.push(taken);
        }

        let mut answering = Vec::new();
        let mut answered_bytes = 0;
        let mut indexing = Vec::new();
        for _ in 0..SAMPLES {
            let scene = self.next_scene().await;
            let (answer, taken) = timed(
                self.server
                    .post(&format!("/outlines/{}/attachments", self.outline))
                    .json(&AttachRequest {
                        attachment: AttachmentDTO::Scene { id: scene },
                        section: self.section.clone(),
                        after: None,
                    }),
            )
            .await;
            answer.assert_status_ok();
            answered_bytes = answer.as_bytes().len();
            answering.push(taken);

            self.outbox.deliver(1_000).await.expect("delivering works");
            let attached = self
                .heard
                .heard()
                .last()
                .cloned()
                .expect("something was published");
            let (indexed, taken) = timed(self.indexer.handle(&attached)).await;
            indexed.expect("indexing should succeed");
            indexing.push(taken);
        }

        format!(
            "{size:>6} scenes | load {:>7} ms (snapshot read {:>7}) | attach {:>7} ms, slowest of {SPAN} {:>7} | REST attach {:>7} ms, answer {:>5} KB | index listener {:>7} ms, of it writing the index {:>7} ms",
            ms(median(loading)),
            ms(median(snapshot_reading)),
            ms(median(attaching)),
            ms(slowest),
            ms(median(answering)),
            answered_bytes / 1_024,
            ms(median(indexing)),
            ms(median(rewriting)),
        )
    }

    async fn report(mut self, backend: &str) {
        println!("{backend}");
        for size in SIZES {
            self.grow_to(size).await;
            println!("{}", self.measured(size).await);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement, run on purpose: cargo test -p weaveling-outline-tests --release cost_per_change -- --ignored --nocapture"]
async fn cost_per_change() {
    // expect: what each change costs is reported in memory
    let heard = Arc::new(FakePublisher::default());
    let ports = OutlineFeature::in_memory(&a_context_telling(&heard), None)
        .await
        .expect("the ports should be ready");
    Bench::on(ports, heard).await.report("memory").await;

    // and: on sqlite
    let fixture = SqliteFixture::setup();
    let pool = fixture.create_database("outline").await;
    for schema in OutlineFeature::sqlite_schema() {
        schema.run(&pool).await.expect("the schema lays down");
    }
    let heard = Arc::new(FakePublisher::default());
    let ports = OutlineFeature::on_sqlite(pool, &a_context_telling(&heard))
        .await
        .expect("the outline wires on SQLite");
    Bench::on(ports, heard).await.report("sqlite").await;
    fixture.cleanup().await;
}
