use std::sync::Arc;

use clock::FixedClock;
use eventsourcing::{AggregateContext, AggregateId, EventMetadata, EventStore, Recorded, Version};
use inbox::KeptHandler;
use outline_core::{
    Attachment, KIND, OutlineCatalog, OutlineEvent, OutlineId, OutlineSummary, ProjectLink,
    SectionId, SectionTitle,
};
use outline_messaging::{CatalogueOutlinesListener, OUTLINE_CATALOG, OUTLINE_CATALOG_SHAPE};
use rebuilds_support::{RebuildRuns, Run, Standing, StartedBy};
use transactions::{InMemoryTransactions, Transactions};

use crate::wiring;
use crate::wiring::Wired;

fn a_workbench() -> Wired {
    wiring::a_workbench(Arc::new(FixedClock::new(clock::at(1_000))))
}

fn recorded(id: &OutlineId, event: OutlineEvent, version: u64) -> Recorded<OutlineEvent> {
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
    async fn an_outline_recorded_holding(&self, scene: &str) -> OutlineId {
        let id = OutlineId::generate(clock::at(1_000));
        let section = SectionId::generate(clock::at(1_000));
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
                        OutlineEvent::Started {
                            project: ProjectLink::from("project_1"),
                        },
                        1,
                    ),
                    recorded(
                        &id,
                        OutlineEvent::SectionAdded {
                            section,
                            under: None,
                            after: None,
                            title: SectionTitle::new("Part One").expect("a plain title"),
                        },
                        2,
                    ),
                    recorded(
                        &id,
                        OutlineEvent::Attached {
                            attachment: Attachment::scene(scene),
                            to: section,
                            after: None,
                        },
                        3,
                    ),
                ],
            )
            .await
            .expect("appending should succeed");
        transaction.finish().await.expect("finishing");

        id
    }

    async fn a_stray_holding(&self, scene: &str) {
        let stray = OutlineId::generate(clock::at(500));
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning");
        self.catalog
            .remember(
                &mut transaction,
                &OutlineSummary {
                    id: stray,
                    project: ProjectLink::from("project_1"),
                },
            )
            .await
            .expect("remembering should succeed");
        self.catalog
            .holds(&mut transaction, stray, 4, &[Attachment::scene(scene)])
            .await
            .expect("indexing should succeed");
        transaction.finish().await.expect("finishing");
    }

    async fn rebuild_started(&self) {
        let mut run = Run::never(
            OUTLINE_CATALOG,
            &[CatalogueOutlinesListener::NAME],
            "outline",
            OUTLINE_CATALOG_SHAPE,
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

    async fn listed(&self) -> Vec<OutlineId> {
        self.catalog
            .in_project(&ProjectLink::from("project_1"))
            .await
            .expect("listing should succeed")
            .into_iter()
            .map(|summary| summary.id)
            .collect()
    }

    async fn holding(&self, scene: &str) -> Vec<OutlineId> {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning");

        self.catalog
            .outlines_holding(&mut transaction, &Attachment::scene(scene))
            .await
            .expect("looking should succeed")
    }
}

#[tokio::test]
async fn a_rebuild_catalogues_every_outline_and_forgets_what_has_no_stream() {
    // given: an outline recorded holding a scene, whose catalog entry was never written
    let wired = a_workbench();
    let outline = wired.an_outline_recorded_holding("scene_1").await;
    // and: an entry kept for an outline nobody ever recorded, holding another scene
    wired.a_stray_holding("scene_2").await;
    // and: an operator asked for the outline catalog to be rebuilt
    wired.rebuild_started().await;

    // when: the chore comes round
    wired.rebuilding.carry_out().await.expect("a round");

    // then: only the outline recorded is listed
    assert_eq!(wired.listed().await, vec![outline]);
    // and: the scene it holds names it
    assert_eq!(wired.holding("scene_1").await, vec![outline]);
    // and: the scene the stray held names no outline
    assert!(wired.holding("scene_2").await.is_empty());
    // and: nothing is kept of the stray, not even the version it was indexed at
    assert_eq!(wired.catalog.count().await.expect("counting"), 1);
    // and: the rebuild is up to date
    let run = wired
        .rebuilds
        .run_of(OUTLINE_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 2);
}
