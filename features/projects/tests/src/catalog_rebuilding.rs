use std::sync::Arc;

use clock::FixedClock;
use eventsourcing::{Agent, Version};
use inbox::KeptHandler;
use projects_core::{ProjectCatalog, ProjectId, ProjectName, ProjectSummary, RawDetails};
use projects_messaging::{CatalogueProjectsListener, PROJECT_CATALOG, PROJECT_CATALOG_SHAPE};
use rebuilds_support::{RebuildRuns, Run, Standing, StartedBy};
use transactions::{InMemoryTransactions, Transactions};

use crate::wiring;
use crate::wiring::Wired;

fn a_workbench() -> Wired {
    wiring::a_workbench(Arc::new(FixedClock::new(clock::at(1_000))))
}

impl Wired {
    async fn rebuild_started(&self) {
        let mut run = Run::never(
            PROJECT_CATALOG,
            &[CatalogueProjectsListener::NAME],
            "projects",
            PROJECT_CATALOG_SHAPE,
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

    async fn names(&self) -> Vec<String> {
        self.catalog
            .all()
            .await
            .expect("listing should succeed")
            .into_iter()
            .map(|summary| summary.name.to_string())
            .collect()
    }
}

#[tokio::test]
async fn a_rebuild_catalogues_every_project_and_forgets_what_has_no_stream() {
    // given: a project started, whose catalog entry was never written
    let wired = a_workbench();
    wired
        .projects
        .start("The Loom", &RawDetails::default(), &Agent::Local)
        .await
        .expect("starting should succeed");
    // and: an entry kept for a project nobody ever recorded
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    wired
        .catalog
        .remember(
            &mut transaction,
            &ProjectSummary {
                id: ProjectId::generate(clock::at(500)),
                version: Version::of(1),
                name: ProjectName::new("A stray").expect("a plain name"),
                created_at: clock::at(500),
                updated_at: clock::at(500),
                trashed_until: None,
            },
        )
        .await
        .expect("remembering should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for the project catalog to be rebuilt
    wired.rebuild_started().await;

    // when: the chore comes round
    wired.rebuilding.carry_out().await.expect("a round");

    // then: only the project recorded is listed
    assert_eq!(wired.names().await, vec!["The Loom"]);
    // and: the rebuild is up to date
    let run = wired
        .rebuilds
        .run_of(PROJECT_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 2);
}
