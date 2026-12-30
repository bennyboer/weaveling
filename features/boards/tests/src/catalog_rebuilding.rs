use std::sync::Arc;

use boards_core::{
    BoardCatalog, BoardEvent, BoardId, BoardSummary, IdeaLink, KIND, ProjectLink, Size, Spot,
};
use boards_messaging::{BOARD_CATALOG, BOARD_CATALOG_SHAPE, CatalogueBoardsListener};
use clock::FixedClock;
use eventsourcing::{AggregateContext, AggregateId, EventMetadata, EventStore, Recorded, Version};
use inbox::KeptHandler;
use rebuilds_support::{RebuildRuns, Run, Standing, StartedBy};
use transactions::{InMemoryTransactions, Transactions};

use crate::wiring;
use crate::wiring::Wired;

fn a_workbench() -> Wired {
    wiring::a_workbench(Arc::new(FixedClock::new(clock::at(1_000))))
}

fn recorded(id: &BoardId, event: BoardEvent, version: u64) -> Recorded<BoardEvent> {
    Recorded {
        metadata: EventMetadata {
            aggregate: AggregateId::from(id),
            kind: KIND,
            version: Version::of(version),
            agent: eventsourcing::an_author(),
            occurred_at: clock::at(1_000),
            is_snapshot: false,
            context: AggregateContext::default(),
        },
        event,
    }
}

impl Wired {
    async fn a_board_recorded_holding(&self, idea: &str) -> BoardId {
        let id = BoardId::generate(clock::at(1_000));
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning");
        self.store
            .append(
                &mut transaction,
                &AggregateId::from(&id),
                KIND,
                Version::ZERO,
                &[
                    recorded(
                        &id,
                        BoardEvent::Started {
                            project: ProjectLink::from("project_1"),
                        },
                        1,
                    ),
                    recorded(
                        &id,
                        BoardEvent::IdeaPinned {
                            idea: IdeaLink::from(idea),
                            at: Spot::at(0, 0),
                            size: Size::CARD,
                        },
                        2,
                    ),
                ],
            )
            .await
            .expect("appending should succeed");
        transaction.finish().await.expect("finishing");

        id
    }

    async fn a_stray_holding(&self, idea: &str) -> BoardId {
        let stray = BoardId::generate(clock::at(500));
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning");
        self.catalog
            .remember(
                &mut transaction,
                &BoardSummary {
                    id: stray,
                    project: ProjectLink::from("project_1"),
                },
            )
            .await
            .expect("remembering should succeed");
        self.catalog
            .holds(&mut transaction, stray, &[IdeaLink::from(idea)])
            .await
            .expect("indexing should succeed");
        transaction.finish().await.expect("finishing");

        stray
    }

    async fn rebuild_started(&self) {
        let mut run = Run::never(
            BOARD_CATALOG,
            &[CatalogueBoardsListener::NAME],
            "boards",
            BOARD_CATALOG_SHAPE,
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

    async fn listed(&self) -> Vec<BoardId> {
        self.catalog
            .in_project(&ProjectLink::from("project_1"))
            .await
            .expect("listing should succeed")
            .into_iter()
            .map(|summary| summary.id)
            .collect()
    }

    async fn holding(&self, idea: &str) -> Vec<BoardId> {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning");

        self.catalog
            .boards_holding(&mut transaction, &IdeaLink::from(idea))
            .await
            .expect("looking should succeed")
    }
}

#[tokio::test]
async fn a_rebuild_catalogues_every_board_and_forgets_what_has_no_stream() {
    // given: a board recorded holding an idea, whose catalog entry was never written
    let wired = a_workbench();
    let board = wired.a_board_recorded_holding("idea_1").await;
    // and: an entry kept for a board nobody ever recorded, holding another idea
    wired.a_stray_holding("idea_2").await;
    // and: an operator asked for the board catalog to be rebuilt
    wired.rebuild_started().await;

    // when: the chore comes round
    wired.rebuilding.carry_out().await.expect("a round");

    // then: only the board recorded is listed
    assert_eq!(wired.listed().await, vec![board]);
    // and: the idea it holds names it
    assert_eq!(wired.holding("idea_1").await, vec![board]);
    // and: the idea the stray held names no board
    assert!(wired.holding("idea_2").await.is_empty());
    // and: the rebuild is up to date
    let run = wired
        .rebuilds
        .run_of(BOARD_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 2);
}
