use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use access::{AccessAuthorizer, InMemoryAccess};
use axum::http::StatusCode;
use axum_test::TestServer;
use clock::FixedClock;
use eventsourcing::{AccountId, Agent};
use live::Broadcaster;
use rebuilds_catalog::InMemoryRebuildCatalog;
use rebuilds_contract::{
    RebuildDTO, RebuildStandingDTO, RebuildStartedByDTO, RebuildsDTO, RebuildsSummaryDTO, refused,
};
use rebuilds_core::{
    AskingError, AskingForRebuilds, CatalogError, RebuildCatalog, RebuildsCore, RebuildsStores,
};
use rebuilds_support::{ListRebuildDTO, RebuildRequestDTO, Standing, StartedBy};
use time::OffsetDateTime;
use time::macros::datetime;
use transactions::{InMemoryTransactions, Transaction, Transactions, Tried};

use crate::TellingRebuilds;

const ASKED: OffsetDateTime = datetime!(2026-12-30 10:30 UTC);

/// Notes each request to rebuild a list, in place of handing it on.
#[derive(Default)]
struct Asked {
    requests: Mutex<Vec<RebuildRequestDTO>>,
}

impl Asked {
    fn requests(&self) -> Vec<RebuildRequestDTO> {
        self.requests.lock().expect("requests").clone()
    }
}

#[async_trait]
impl AskingForRebuilds for Asked {
    async fn ask(
        &self,
        _transaction: &mut Transaction,
        request: &RebuildRequestDTO,
    ) -> Result<(), AskingError> {
        self.requests
            .lock()
            .expect("requests")
            .push(request.clone());

        Ok(())
    }
}

struct Rebuilt {
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn RebuildCatalog>,
    asked: Arc<Asked>,
    server: TestServer,
}

impl Rebuilt {
    /// Where there are no accounts, so everyone may see the rebuilds.
    fn nothing_yet() -> Self {
        Self::seen_by(
            AccessAuthorizer::new(Arc::new(InMemoryAccess::new())).without_accounts(),
            Agent::Local,
        )
    }

    /// Where there are accounts, seen by ada, who is no operator.
    fn with_accounts() -> Self {
        Self::seen_by(
            AccessAuthorizer::new(Arc::new(InMemoryAccess::new())),
            Agent::Account(AccountId::from("account_ada")),
        )
    }

    fn seen_by(access: AccessAuthorizer, agent: Agent) -> Self {
        let transactions: Arc<dyn Transactions> = Arc::new(InMemoryTransactions::new());
        let catalog: Arc<dyn RebuildCatalog> = Arc::new(TellingRebuilds::around(
            Arc::new(InMemoryRebuildCatalog::new()),
            live::Teller::new(Broadcaster::new()),
        ));
        let asked = Arc::new(Asked::default());
        let rebuilds = RebuildsCore::new(
            RebuildsStores {
                transactions: transactions.clone(),
                catalog: catalog.clone(),
                asking: asked.clone(),
            },
            access.clone(),
            Arc::new(access),
            Arc::new(FixedClock::new(ASKED)),
        );
        let server = TestServer::builder()
            .http_transport()
            .build(crate::router(rebuilds).served_as(agent));

        Self {
            transactions,
            catalog,
            asked,
            server,
        }
    }

    async fn changed(&self, rebuild: ListRebuildDTO) {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.catalog
                .keep(transaction, &rebuild)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("keeping a list's rebuild should succeed");
    }
}

fn a_rebuild(list: &str, standing: Standing, moved_at: OffsetDateTime) -> ListRebuildDTO {
    ListRebuildDTO {
        list: list.to_owned(),
        listeners: vec!["catalogue-scene".to_owned()],
        feature: "scenes".to_owned(),
        shape_kept: Some(3),
        shape_wanted: 4,
        standing,
        started_at: Some(datetime!(2026-12-30 10:02 UTC)),
        started_by: StartedBy::Automatically,
        finished_at: None,
        moved_at: Some(moved_at),
        done: 41_200,
        about: 120_000,
        failed: Vec::new(),
        failures: 0,
        changes: 1,
    }
}

#[tokio::test]
async fn every_list_is_answered_with_how_its_rebuild_stands() {
    // given: a list rebuilt now, which moved on a minute ago
    let rebuilt = Rebuilt::nothing_yet();
    rebuilt
        .changed(a_rebuild(
            "scene-catalog",
            Standing::Running,
            datetime!(2026-12-30 10:29 UTC),
        ))
        .await;

    // when: the rebuilds are asked for
    let response = rebuilt.server.get("/rebuilds").await;

    // then: the list is shown with all it holds, and is not stuck
    response.assert_status_ok();
    let RebuildsDTO { lists } = response.json();
    assert_eq!(
        lists,
        vec![RebuildDTO {
            list: "scene-catalog".to_owned(),
            feature: "scenes".to_owned(),
            shape_kept: Some(3),
            shape_wanted: 4,
            standing: RebuildStandingDTO::Running,
            started_at: Some("2026-12-30T10:02:00Z".to_owned()),
            started_by: RebuildStartedByDTO::Automatically,
            finished_at: None,
            done: 41_200,
            about: 120_000,
            failed: Vec::new(),
            failures: 0,
            stuck: false,
        }]
    );
}

#[tokio::test]
async fn a_rebuild_that_has_not_moved_on_for_long_is_answered_as_stuck() {
    // given: a list rebuilt now that last moved on twenty minutes ago
    let rebuilt = Rebuilt::nothing_yet();
    rebuilt
        .changed(a_rebuild(
            "scene-catalog",
            Standing::Running,
            datetime!(2026-12-30 10:10 UTC),
        ))
        .await;

    // when: the rebuilds are asked for
    let RebuildsDTO { lists } = rebuilt.server.get("/rebuilds").await.json();

    // then: it is stuck
    assert!(lists[0].stuck);
}

#[tokio::test]
async fn the_summary_counts_the_lists_rebuilt_now_or_waiting() {
    // given: one list running, one waiting and one up to date
    let rebuilt = Rebuilt::nothing_yet();
    let moved_at = datetime!(2026-12-30 10:29 UTC);
    rebuilt
        .changed(a_rebuild("scene-catalog", Standing::Running, moved_at))
        .await;
    rebuilt
        .changed(a_rebuild(
            "scenes-remember-projects",
            Standing::Waiting {
                owner: "projects".to_owned(),
            },
            moved_at,
        ))
        .await;
    rebuilt
        .changed(a_rebuild("catalogue-idea", Standing::UpToDate, moved_at))
        .await;

    // when: the summary is asked for
    let response = rebuilt.server.get("/rebuilds/summary").await;

    // then: two are running
    response.assert_status_ok();
    assert_eq!(
        response.json::<RebuildsSummaryDTO>(),
        RebuildsSummaryDTO { running: 2 }
    );
}

#[tokio::test]
async fn a_list_up_to_date_may_be_rebuilt() {
    // given: a list up to date
    let rebuilt = Rebuilt::nothing_yet();
    rebuilt
        .changed(a_rebuild(
            "scene-catalog",
            Standing::UpToDate,
            datetime!(2026-12-30 10:00 UTC),
        ))
        .await;

    // when: it is asked to be rebuilt
    let response = rebuilt.server.post("/rebuilds/scene-catalog").await;

    // then: the asking is accepted
    response.assert_status(StatusCode::ACCEPTED);
    // and: the feature keeping it is asked to rebuild it
    assert_eq!(
        rebuilt.asked.requests(),
        vec![RebuildRequestDTO {
            list: "scene-catalog".to_owned(),
            by: StartedBy::Operator {
                account: "local".to_owned(),
            },
            requested_at: ASKED,
        }]
    );
}

#[tokio::test]
async fn a_list_rebuilt_already_is_refused() {
    // given: a list rebuilt now
    let rebuilt = Rebuilt::nothing_yet();
    rebuilt
        .changed(a_rebuild(
            "scene-catalog",
            Standing::Running,
            datetime!(2026-12-30 10:29 UTC),
        ))
        .await;

    // when: it is asked to be rebuilt again
    let response = rebuilt.server.post("/rebuilds/scene-catalog").await;

    // then: it is refused as running already
    response.assert_status(StatusCode::CONFLICT);
    assert_eq!(
        response.json::<serde_json::Value>()["type"],
        refused::ALREADY_RUNNING
    );
    // and: nobody is asked
    assert!(rebuilt.asked.requests().is_empty());
}

#[tokio::test]
async fn a_list_nobody_told_of_is_not_found() {
    // given: nothing told
    let rebuilt = Rebuilt::nothing_yet();

    // when: a list is asked to be rebuilt
    let response = rebuilt.server.post("/rebuilds/scene-catalog").await;

    // then: it is not found
    response.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(
        response.json::<serde_json::Value>()["type"],
        refused::UNKNOWN_LIST
    );
}

#[tokio::test]
async fn only_an_operator_sees_and_starts_the_rebuilds() {
    // given: accounts, and ada who is no operator
    let rebuilt = Rebuilt::with_accounts();

    // when: she asks for the rebuilds, their summary, and to rebuild a list
    let all = rebuilt.server.get("/rebuilds").await;
    let summary = rebuilt.server.get("/rebuilds/summary").await;
    let rebuild = rebuilt.server.post("/rebuilds/scene-catalog").await;

    // then: each is forbidden
    for answered in [all, summary, rebuild] {
        answered.assert_status(StatusCode::FORBIDDEN);
        assert_eq!(
            answered.json::<serde_json::Value>()["type"],
            refused::NOT_AN_OPERATOR
        );
    }
}

#[tokio::test]
async fn a_copy_waiting_for_its_owner_may_be_asked_for_again() {
    // given: a copy waiting for the projects to tell everything again
    let rebuilt = Rebuilt::nothing_yet();
    rebuilt
        .changed(a_rebuild(
            "guest-project-names",
            Standing::Waiting {
                owner: "projects".to_owned(),
            },
            datetime!(2026-12-30 09:00 UTC),
        ))
        .await;

    // when: it is asked to be rebuilt again
    let response = rebuilt.server.post("/rebuilds/guest-project-names").await;

    // then: it is taken, and the feature keeping it is asked
    response.assert_status(StatusCode::ACCEPTED);
    assert_eq!(rebuilt.asked.requests().len(), 1);
}
