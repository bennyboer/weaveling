#![cfg(feature = "postgres")]

mod instances;
mod journeys;
mod load;
mod mail_drop;
mod postgres;

use async_trait::async_trait;
use test_harness::NatsFixture;
use weaveling_instance::{Messages, Storage, Transport};

use journeys::{Backend, Journey, until};
use postgres::OnPostgres;

/// The work kept in PostgreSQL, as served, and the messages travelling on a stream of the journey's own on NATS.
struct OnPostgresOverNats {
    postgres: OnPostgres,
    nats: NatsFixture,
    messages: Messages,
}

#[async_trait]
impl Backend for OnPostgresOverNats {
    async fn setup() -> Self {
        let postgres = OnPostgres::setup().await;
        let nats = NatsFixture::setup().await;
        let messages = Transport::Nats {
            address: nats.address(),
            root: nats.root().to_owned(),
            max_bytes: jetstream::MAX_BYTES,
        }
        .connected()
        .await
        .expect("the test's NATS takes the stream");

        Self {
            postgres,
            nats,
            messages,
        }
    }

    fn storage(&self) -> Storage {
        self.postgres.storage()
    }

    fn messages(&self) -> Messages {
        self.messages.clone()
    }

    async fn read(&self, database: &str, query: &'static str) -> Vec<String> {
        self.postgres.read(database, query).await
    }

    async fn count(&self, database: &str, query: &'static str) -> i64 {
        self.postgres.count(database, query).await
    }

    async fn cleanup(self) {
        self.postgres.cleanup().await;
        self.nats.cleanup().await;
    }
}

journeys!(OnPostgresOverNats);

#[tokio::test(flavor = "multi_thread")]
async fn what_is_relayed_travels_on_the_journeys_own_stream() {
    // given: a project on a relayed server
    let journey = Journey::<OnPostgresOverNats>::relayed().await;
    let project = journey.project("On the stream").await;

    // when: an idea is captured in it, and reaches its catalog
    journey.idea(&project, "A girl in a wood").await;
    assert!(
        until(|| async {
            journey.read(&format!("/api/ideas?project={project}")).await["ideas"][0]["title"]
                == "A girl in a wood"
        })
        .await
    );

    // then: the journey's own stream carried what was relayed
    let mut stream = journey
        .backend
        .nats
        .context()
        .get_stream(journey.backend.nats.root())
        .await
        .expect("the journey's stream should be declared");
    let carried = stream
        .info()
        .await
        .expect("the stream should tell what it carried")
        .state
        .last_sequence;
    assert!(
        carried >= 2,
        "the project's start and the idea's capture should have travelled on NATS, not {carried}"
    );
    journey.end().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a load test, run by hand as the README says"]
async fn writers_typing_are_carried_by_the_stream_and_the_listeners_keep_up() {
    // given: an instance served on PostgreSQL and NATS, and a scene for each writer
    let backend = OnPostgresOverNats::setup().await;
    let load = load::Load::from_environment();
    let served = load::Served::on(load, backend.storage(), backend.messages()).await;
    let scenes = served.scenes(load.writers).await;
    let tap = load::Tap::on(&backend.nats).await;

    // when: every writer types into its scene
    let keystrokes = load::typed(load, &served, scenes).await;

    // then: the listeners catch up with what was published once the writers stop
    let report = tap.report(load, keystrokes, &backend.nats).await;
    eprintln!("{report}");
    assert!(report.caught_up_after.is_some(), "{report}");
    served.end().await;
    backend.cleanup().await;
}
