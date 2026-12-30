use std::sync::Arc;

use clock::FixedClock;
use eventsourcing::{Agent, Version};
use ideas_core::{IdeaCatalog, IdeaId, IdeaSummary, IdeaTitle, ProjectLink};
use ideas_messaging::{CatalogueIdeasListener, IDEA_CATALOG, IDEA_CATALOG_SHAPE};
use inbox::KeptHandler;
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
            IDEA_CATALOG,
            &[CatalogueIdeasListener::NAME],
            "ideas",
            IDEA_CATALOG_SHAPE,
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

    async fn titles(&self) -> Vec<String> {
        self.catalog
            .in_project(&ProjectLink::from("project_1"))
            .await
            .expect("listing should succeed")
            .into_iter()
            .map(|summary| summary.title.to_string())
            .collect()
    }
}

#[tokio::test]
async fn a_rebuild_catalogues_every_idea_and_forgets_what_has_no_stream() {
    // given: an idea captured, whose catalog entry was never written
    let wired = a_workbench();
    wired
        .ideas
        .capture("project_1", "The Loom", &Agent::Local)
        .await
        .expect("capturing should succeed");
    // and: an entry kept for an idea nobody ever recorded
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    wired
        .catalog
        .remember(
            &mut transaction,
            &IdeaSummary {
                id: IdeaId::generate(clock::at(500)),
                version: Version::of(1),
                project: ProjectLink::from("project_1"),
                title: IdeaTitle::new("A stray").expect("a plain title"),
                in_the_trash: false,
            },
        )
        .await
        .expect("remembering should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for the idea catalog to be rebuilt
    wired.rebuild_started().await;

    // when: the chore comes round
    wired.rebuilding.carry_out().await.expect("a round");

    // then: only the idea recorded is listed
    assert_eq!(wired.titles().await, vec!["The Loom"]);
    // and: the rebuild is up to date
    let run = wired
        .rebuilds
        .run_of(IDEA_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 2);
}
