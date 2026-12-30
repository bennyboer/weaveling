use std::sync::Arc;

use chores::Chore;
use clock::{Clock, FixedClock};
use eventsourcing::Agent;
use messaging::{FakePublisher, Listener};
use outbox::{InMemoryOutbox, Outbox};
use projects_contract::{ProjectRestatedDTO, RESTATED, RestatedStandingDTO};
use projects_core::RawDetails;
use projects_messaging::{PROJECT_RESTATEMENT, ProjectRestatement};
use rebuilds_support::{
    InMemoryRebuildRuns, RebuildLists, RebuildRequestDTO, RebuildRuns, RebuildStores, Standing,
    StartedBy,
};
use time::Duration;
use transactions::InMemoryTransactions;

use crate::wiring;
use crate::wiring::Wired;

struct Bench {
    wired: Wired,
    clock: Arc<FixedClock>,
    heard: Arc<FakePublisher>,
    outbox: Arc<InMemoryOutbox>,
    runs: Arc<InMemoryRebuildRuns>,
    rebuilding: RebuildLists,
}

fn a_bench() -> Bench {
    let clock = Arc::new(FixedClock::new(clock::at(1_000)));
    let wired = wiring::a_workbench(clock.clone());
    let heard = Arc::new(FakePublisher::default());
    let outbox = Arc::new(InMemoryOutbox::new(heard.clone(), clock.clone()));
    let transactions = Arc::new(InMemoryTransactions::new());
    let runs = Arc::new(InMemoryRebuildRuns::new());
    let rebuilding = RebuildLists::of(
        "rebuild-project-lists",
        "projects",
        vec![Arc::new(ProjectRestatement::new(
            wired.projects.clone(),
            outbox.clone(),
            transactions.clone(),
            clock.clone(),
        ))],
        RebuildStores {
            runs: runs.clone(),
            transactions,
            outbox: outbox.clone(),
            clock: clock.clone(),
        },
    );

    Bench {
        wired,
        clock,
        heard,
        outbox,
        runs,
        rebuilding,
    }
}

impl Bench {
    async fn a_project(&self, named: &str) -> String {
        let (id, _) = self
            .wired
            .projects
            .start(named, &RawDetails::default(), &Agent::Local)
            .await
            .expect("starting should succeed");
        self.wired.settle().await;

        id.to_string()
    }

    async fn trashed(&self, id: &str) {
        self.wired
            .projects
            .trash(id, None, &Agent::Local)
            .await
            .expect("trashing should succeed");
        self.wired.settle().await;
    }

    async fn deleted(&self, id: &str) {
        self.trashed(id).await;
        self.wired
            .projects
            .purge(id)
            .await
            .expect("deleting should succeed");
        self.wired.settle().await;
    }

    async fn restated(&self) -> Vec<ProjectRestatedDTO> {
        self.clock.set(clock::at(1_000) + Duration::days(1));
        let request = RebuildRequestDTO {
            list: PROJECT_RESTATEMENT.to_owned(),
            by: StartedBy::Automatically,
            requested_at: self.clock.now(),
        };
        self.rebuilding
            .on_request("start-project-rebuilds")
            .handle(&request.message())
            .await
            .expect("the request is taken");
        self.rebuilding.carry_out().await.expect("a round");
        self.outbox.deliver(100).await.expect("delivering");

        let mut told: Vec<ProjectRestatedDTO> = self
            .heard
            .heard()
            .iter()
            .filter(|message| message.routing.to_string() == RESTATED)
            .map(|message| message.payload_as().expect("a restated project"))
            .collect();
        told.sort_by(|one, other| one.id.cmp(&other.id));

        told
    }
}

fn kept(id: &str, version: u64, name: &str, in_the_trash: bool) -> ProjectRestatedDTO {
    ProjectRestatedDTO {
        id: id.to_owned(),
        version,
        standing: RestatedStandingDTO::Kept {
            name: name.to_owned(),
            in_the_trash,
        },
    }
}

#[tokio::test]
async fn the_restatement_tells_every_project_again_as_it_stands_once_it_is_asked_for() {
    // given: a project kept, one in the trash and one deleted
    let bench = a_bench();
    let loom = bench.a_project("The Loom").await;
    let shed = bench.a_project("The Shed").await;
    bench.trashed(&shed).await;
    let attic = bench.a_project("The Attic").await;
    bench.deleted(&attic).await;

    // when: the restatement is asked for and runs
    let told = bench.restated().await;

    // then: each project is told again at the version it stands at
    let mut expected = vec![
        kept(&loom, 1, "The Loom", false),
        kept(&shed, 2, "The Shed", true),
        ProjectRestatedDTO {
            id: attic.clone(),
            version: 3,
            standing: RestatedStandingDTO::Deleted,
        },
    ];
    expected.sort_by(|one, other| one.id.cmp(&other.id));
    assert_eq!(told, expected);
    // and: the restatement is finished
    let run = bench
        .runs
        .run_of(PROJECT_RESTATEMENT)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 3);
    assert_eq!(run.rebuild.failures, 0);
}

#[tokio::test]
async fn the_restatement_never_runs_by_itself() {
    // given: a project
    let bench = a_bench();
    bench.a_project("The Loom").await;

    // when: rounds go by without anybody asking
    bench.rebuilding.carry_out().await.expect("a round");
    bench.rebuilding.carry_out().await.expect("a round");
    bench.outbox.deliver(100).await.expect("delivering");

    // then: no project is told again
    assert!(
        bench
            .heard
            .heard()
            .iter()
            .all(|message| message.routing.to_string() != RESTATED)
    );
}

#[test]
fn the_copies_of_the_projects_wait_for_this_restatement() {
    // expect: a copy names the feature and the list that tell every project again
    assert_eq!(
        projects_support::OWNER,
        <projects_wiring::ProjectFeature as ::wiring::Feature>::NAME
    );
    assert_eq!(projects_support::RESTATEMENT, PROJECT_RESTATEMENT);
}
