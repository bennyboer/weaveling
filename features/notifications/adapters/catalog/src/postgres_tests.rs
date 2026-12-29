use async_trait::async_trait;
use notifications_core::{Channel, KnownProjects, NoticeCatalog, NoticeSummary};
use projects_support::PostgresKnownProjects;
use test_harness::PostgresFixture;
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::{PostgresTransactions, Transactions, Tried};

use crate::postgres;
use crate::postgres::PostgresNoticeCatalog;
use crate::suite::Workbench;

struct OnPostgres {
    fixture: PostgresFixture,
    transactions: PostgresTransactions,
    store: PostgresNoticeCatalog,
    projects: PostgresKnownProjects,
    tombstones: PostgresTombstones,
}

#[async_trait]
impl Workbench for OnPostgres {
    type Store = PostgresNoticeCatalog;

    async fn setup() -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("notifications").await;
        for laying in [
            postgres::migrations(),
            projects_support::postgres::migrations(),
            tombstones::postgres::migrations(),
        ] {
            laying
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");
        }

        Self {
            fixture,
            transactions: PostgresTransactions::new(pool.clone()),
            store: PostgresNoticeCatalog::new(pool.clone()),
            projects: PostgresKnownProjects::new(pool.clone()),
            tombstones: PostgresTombstones::new(pool),
        }
    }

    fn store(&self) -> &Self::Store {
        &self.store
    }

    fn projects(&self) -> &dyn KnownProjects {
        &self.projects
    }

    fn tombstones(&self) -> &dyn Tombstones {
        &self.tombstones
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.transactions
    }

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

crate::conformance_tests!(OnPostgres);

#[tokio::test]
async fn a_notice_forgotten_while_its_cataloguing_is_under_way_stays_forgotten() {
    // given: a notice's cataloguing under way
    let bench = OnPostgres::setup().await;
    let notice: NoticeSummary = crate::suite::a_summary("account_bo", 1_000, 1, false);
    let mut cataloguing = bench
        .transactions
        .begin()
        .await
        .expect("beginning should succeed");
    bench
        .store
        .remember(&mut cataloguing, &notice)
        .await
        .expect("remembering should succeed");

    // when: it is forgotten meanwhile
    tokio::join!(
        async {
            transactions::retrying!(&bench.transactions, |forgetting| {
                bench
                    .store
                    .forget(forgetting, &notice.id, OffsetDateTime::UNIX_EPOCH)
                    .await
                    .map_err(Tried::Refused)
            })
            .expect("forgetting should succeed");
        },
        async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            match cataloguing.finish().await {
                Ok(()) | Err(transactions::Failure::LostRace) => {}
                Err(failed) => panic!("committing should succeed or lose the race: {failed:?}"),
            }
        }
    );

    // then: it is listed no more
    assert!(
        bench
            .store
            .open_for(
                notice
                    .account
                    .as_ref()
                    .expect("the notice is for an account"),
                Channel::Bell,
                100,
            )
            .await
            .expect("listing should succeed")
            .is_empty(),
        "a forget that did not wait would leave the row the cataloguing was writing"
    );
    bench.cleanup().await;
}
