use std::sync::Arc;

use clock::FixedClock;
use eventsourcing::Agent;
use inbox::KeptHandler;
use readings_core::{
    Extent, ProjectLink, ReadingCopyCatalog, ReadingCopyId, ReadingCopyName, ReadingCopySummary,
    Shared, Times,
};
use readings_messaging::{
    CatalogueReadingCopiesListener, READING_COPY_CATALOG, READING_COPY_CATALOG_SHAPE,
};
use rebuilds_support::{RebuildRuns, Run, Standing, StartedBy};
use transactions::{InMemoryTransactions, Transactions};

use crate::wiring;
use crate::wiring::Wired;

async fn a_workbench() -> Wired {
    wiring::a_workbench(Arc::new(FixedClock::new(clock::at(1_000)))).await
}

impl Wired {
    async fn a_reading_copy_made(&self, named: &str) {
        self.readings
            .make_copy(
                "project_loom",
                named,
                &Shared::Book,
                None,
                None,
                &Agent::Local,
            )
            .await
            .expect("making a reading copy should succeed");
    }

    async fn a_stray_reading_copy(&self, named: &str) {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning");
        self.reading_copy_catalog
            .remember(
                &mut transaction,
                &ReadingCopySummary {
                    copy: ReadingCopyId::generate(clock::at(500)),
                    project: ProjectLink::from("project_loom"),
                    name: ReadingCopyName::new(named).expect("a plain name"),
                    made_by: Agent::Local,
                    made_at: clock::at(500),
                    extent: Extent::Book,
                    times: Times {
                        open_until: None,
                        deleted_on: None,
                    },
                },
            )
            .await
            .expect("remembering should succeed");
        transaction.finish().await.expect("finishing");
    }

    async fn rebuild_started(&self) {
        let mut run = Run::never(
            READING_COPY_CATALOG,
            &[CatalogueReadingCopiesListener::NAME],
            "readings",
            READING_COPY_CATALOG_SHAPE,
        );
        run.start(
            StartedBy::Operator {
                account: "account_1".to_owned(),
            },
            0,
            clock::at(1_000),
        );
        let transactions = InMemoryTransactions::new();
        let mut transaction = transactions.begin().await.expect("beginning");
        assert!(
            self.rebuilds
                .keep(&mut transaction, &run, None)
                .await
                .expect("keeping")
        );
        transaction.finish().await.expect("finishing");
    }

    async fn reading_copies_listed(&self) -> Vec<String> {
        self.reading_copy_catalog
            .copies_of(&ProjectLink::from("project_loom"))
            .await
            .expect("listing should succeed")
            .into_iter()
            .map(|summary| summary.name.to_string())
            .collect()
    }
}

#[tokio::test]
async fn a_rebuild_catalogues_every_reading_copy_and_forgets_what_has_no_stream() {
    // given: a reading copy made, whose catalog entry was never written
    let wired = a_workbench().await;
    wired.a_reading_copy_made("For Lena").await;
    // and: an entry kept for a reading copy nobody ever made
    wired.a_stray_reading_copy("A stray").await;
    // and: an operator asked for the list of reading copies to be rebuilt
    wired.rebuild_started().await;

    // when: the chore comes round
    wired.rebuilding.carry_out().await.expect("a round");

    // then: only the reading copy made is listed
    assert_eq!(wired.reading_copies_listed().await, vec!["For Lena"]);
    // and: the rebuild is up to date
    let run = wired
        .rebuilds
        .run_of(READING_COPY_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 2);
}
