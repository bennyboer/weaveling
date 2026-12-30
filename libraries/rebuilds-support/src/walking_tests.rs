use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chores::Chore;
use clock::FixedClock;
use messaging::{FakePublisher, Listener, RoutingKey};
use outbox::{InMemoryOutbox, Outbox};
use transactions::{InMemoryTransactions, Transactions};

use crate::{
    CHANGED, Failed, InMemoryRebuildRuns, ListRebuildDTO, REQUESTED, Rebuild, RebuildLists,
    RebuildRequestDTO, RebuildRuns, RebuildStores, RestatedCopy, Run, Standing, StartedBy,
};

const LIST: &str = "scene-catalog";

struct Listed {
    shape: u32,
    streams: BTreeSet<String>,
    kept: Mutex<BTreeSet<String>>,
    recatalogued: Mutex<Vec<String>>,
    failing: BTreeSet<String>,
    restarted_at: Option<(String, Arc<InMemoryRebuildRuns>)>,
}

impl Listed {
    fn of(shape: u32, streams: &[&str], kept: &[&str]) -> Self {
        Self {
            shape,
            streams: streams.iter().map(|each| (*each).to_owned()).collect(),
            kept: Mutex::new(kept.iter().map(|each| (*each).to_owned()).collect()),
            recatalogued: Mutex::new(Vec::new()),
            failing: BTreeSet::new(),
            restarted_at: None,
        }
    }

    fn failing_at(mut self, id: &str) -> Self {
        self.failing.insert(id.to_owned());
        self
    }

    fn restarted_at(mut self, id: &str, runs: Arc<InMemoryRebuildRuns>) -> Self {
        self.restarted_at = Some((id.to_owned(), runs));
        self
    }

    async fn restart(&self, runs: &InMemoryRebuildRuns) {
        let mut run = runs.run_of(LIST).await.expect("reading").expect("a run");
        let kept_at = Some(run.rebuild.changes);
        let operator = StartedBy::Operator {
            account: "account_1".to_owned(),
        };
        run.start(operator, 0, clock::at(10_000));
        run.count_change(clock::at(10_000));
        let transactions = InMemoryTransactions::new();
        let mut transaction = transactions.begin().await.expect("beginning");
        assert!(
            runs.keep(&mut transaction, &run, kept_at)
                .await
                .expect("keeping")
        );
        transaction.finish().await.expect("finishing");
    }

    fn kept(&self) -> Vec<String> {
        self.kept.lock().expect("kept").iter().cloned().collect()
    }

    fn recatalogued(&self) -> Vec<String> {
        self.recatalogued.lock().expect("recatalogued").clone()
    }
}

fn after(ids: impl Iterator<Item = String>, after: Option<&str>, at_most: u64) -> Vec<String> {
    ids.filter(|id| after.is_none_or(|after| id.as_str() > after))
        .take(at_most as usize)
        .collect()
}

#[async_trait]
impl Rebuild for Listed {
    fn named(&self) -> &'static str {
        LIST
    }

    fn listeners(&self) -> &'static [&'static str] {
        &["catalogue-scene"]
    }

    fn shape(&self) -> u32 {
        self.shape
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.kept.lock().expect("kept").len() as u64)
    }

    async fn streams_after(&self, from: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(after(self.streams.iter().cloned(), from, at_most))
    }

    async fn kept_after(&self, from: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        let kept = self.kept();

        Ok(after(kept.into_iter(), from, at_most))
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        self.recatalogued
            .lock()
            .expect("recatalogued")
            .push(id.to_owned());
        if let Some((at, runs)) = &self.restarted_at
            && at == id
        {
            self.restart(runs).await;
        }
        if self.failing.contains(id) {
            return Err("the entry could not be written".into());
        }
        let mut kept = self.kept.lock().expect("kept");
        if self.streams.contains(id) {
            kept.insert(id.to_owned());
        } else {
            kept.remove(id);
        }

        Ok(())
    }
}

const COPY: &str = "guest-project-names";

struct Copied;

impl RestatedCopy for Copied {
    fn named(&self) -> &'static str {
        COPY
    }

    fn shape(&self) -> u32 {
        1
    }

    fn owner(&self) -> &'static str {
        "projects"
    }

    fn restatement(&self) -> &'static str {
        "project-restatement"
    }
}

struct Bench {
    runs: Arc<InMemoryRebuildRuns>,
    outbox: Arc<InMemoryOutbox>,
    heard: Arc<FakePublisher>,
    clock: Arc<FixedClock>,
}

impl Bench {
    fn new() -> Self {
        let clock = Arc::new(FixedClock::new(clock::at(10_000)));
        let heard = Arc::new(FakePublisher::default());

        Self {
            runs: Arc::new(InMemoryRebuildRuns::new()),
            outbox: Arc::new(InMemoryOutbox::new(heard.clone(), clock.clone())),
            heard,
            clock,
        }
    }

    fn stores(&self) -> RebuildStores {
        RebuildStores {
            runs: self.runs.clone(),
            transactions: Arc::new(InMemoryTransactions::new()),
            outbox: self.outbox.clone(),
            clock: self.clock.clone(),
        }
    }

    fn chore(&self, list: Arc<Listed>) -> RebuildLists {
        RebuildLists::of("rebuild-scene-lists", "scenes", vec![list], self.stores())
    }

    fn copying(&self) -> RebuildLists {
        RebuildLists::of("rebuild-guest-lists", "guests", Vec::new(), self.stores())
            .copying(vec![Arc::new(Copied)])
    }

    async fn heard_as(&self, routing: &str) -> Vec<messaging::Message> {
        self.outbox.deliver(100).await.expect("delivering");
        let routing = RoutingKey::parse(routing).expect("a plain key");

        self.heard
            .heard()
            .into_iter()
            .filter(|message| message.routing == routing)
            .collect()
    }

    async fn told(&self) -> Vec<ListRebuildDTO> {
        self.heard_as(CHANGED)
            .await
            .iter()
            .map(|message| crate::list_rebuild_in(message).expect("a rebuild told"))
            .collect()
    }

    async fn asked(&self) -> Vec<RebuildRequestDTO> {
        self.heard_as(REQUESTED)
            .await
            .iter()
            .map(|message| crate::rebuild_request_in(message).expect("a rebuild request"))
            .collect()
    }

    async fn run_of(&self, list: &str) -> Run {
        self.runs
            .run_of(list)
            .await
            .expect("reading")
            .expect("a run")
    }
}

#[tokio::test]
async fn a_list_never_rebuilt_is_rebuilt_by_itself_and_told_up_to_date() {
    // given: a list missing one entry and keeping one whose stream is gone
    let bench = Bench::new();
    let list = Arc::new(Listed::of(
        1,
        &["scene_a", "scene_b"],
        &["scene_a", "scene_gone"],
    ));

    // when: the chore comes round
    let walked = bench
        .chore(list.clone())
        .carry_out()
        .await
        .expect("a round");

    // then: every id was written again once, in order
    assert_eq!(walked, 3);
    assert_eq!(list.recatalogued(), ["scene_a", "scene_b", "scene_gone"]);
    // and: the list keeps what the streams hold
    assert_eq!(list.kept(), ["scene_a", "scene_b"]);
    // and: it is told up to date, of the shape wanted, started by itself
    let told = bench.told().await;
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].standing, Standing::UpToDate);
    assert_eq!(told[0].shape_kept, Some(1));
    assert_eq!(told[0].started_by, StartedBy::Automatically);
    assert_eq!(told[0].done, 3);
}

#[tokio::test]
async fn a_list_up_to_date_is_told_once_after_the_start_and_then_left_alone() {
    // given: a list rebuilt once
    let bench = Bench::new();
    let list = Arc::new(Listed::of(1, &["scene_a"], &[]));
    let chore = bench.chore(list.clone());
    chore.carry_out().await.expect("a round");
    bench.told().await;

    // when: the chore comes round again
    let walked = chore.carry_out().await.expect("a round");

    // then: it walks nothing and tells nothing new
    assert_eq!(walked, 0);
    assert_eq!(bench.told().await.len(), 1);
    // and: a chore of an instance started anew tells it once
    bench
        .chore(list.clone())
        .carry_out()
        .await
        .expect("a round");
    assert_eq!(bench.told().await.len(), 2);
    assert_eq!(list.recatalogued(), ["scene_a"]);
}

#[tokio::test]
async fn an_entry_that_fails_is_named_and_the_rebuild_still_finishes() {
    // given: a list one entry of which cannot be written
    let bench = Bench::new();
    let list = Arc::new(Listed::of(1, &["scene_a", "scene_b"], &[]).failing_at("scene_a"));

    // when: the chore comes round
    bench
        .chore(list.clone())
        .carry_out()
        .await
        .expect("a round");

    // then: the rebuild finished
    let run = bench
        .runs
        .run_of(LIST)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    // and: the failed entry is named and counted
    assert_eq!(run.rebuild.failed, ["scene_a"]);
    assert_eq!(run.rebuild.failures, 1);
    // and: the others were written
    assert_eq!(list.kept(), ["scene_b"]);
}

#[tokio::test]
async fn a_list_longer_than_a_step_is_walked_to_its_end() {
    // given: a list with more streams than one step takes
    let bench = Bench::new();
    let named: Vec<String> = (0..(crate::IDS_EACH_STEP * 2 + 50))
        .map(|each| format!("scene_{each:05}"))
        .collect();
    let streams: Vec<&str> = named.iter().map(String::as_str).collect();
    let list = Arc::new(Listed::of(1, &streams, &[]));

    // when: the chore comes round
    bench
        .chore(list.clone())
        .carry_out()
        .await
        .expect("a round");

    // then: every stream was written once
    assert_eq!(list.recatalogued(), named);
    assert_eq!(list.kept(), named);
}

#[tokio::test]
async fn a_raised_shape_rebuilds_the_list_again() {
    // given: a list rebuilt at shape 1
    let bench = Bench::new();
    bench
        .chore(Arc::new(Listed::of(1, &["scene_a"], &[])))
        .carry_out()
        .await
        .expect("a round");

    // when: a version wanting shape 2 comes round
    let raised = Arc::new(Listed::of(2, &["scene_a"], &["scene_a"]));
    bench
        .chore(raised.clone())
        .carry_out()
        .await
        .expect("a round");

    // then: it was rebuilt again, to shape 2
    assert_eq!(raised.recatalogued(), ["scene_a"]);
    let told = bench.told().await;
    assert_eq!(told.last().expect("told").shape_kept, Some(2));
}

#[tokio::test]
async fn a_walk_whose_run_changed_meanwhile_is_left_for_the_next_round() {
    // given: a list kept up to date at its first shape
    let bench = Bench::new();
    up_to_date(&bench, Arc::new(Listed::of(0, &[], &[]))).await;
    // and: raised to a shape that rebuilds it, longer than a step
    let ids: Vec<String> = (0..150).map(|each| format!("scene_{each:03}")).collect();
    let named: Vec<&str> = ids.iter().map(String::as_str).collect();
    let list = Listed::of(1, &named, &[]).restarted_at("scene_050", bench.runs.clone());

    // when: an operator starts it again while the chore walks its first step
    let walked = bench
        .chore(Arc::new(list))
        .carry_out()
        .await
        .expect("a round");

    // then: the round stops there
    assert_eq!(walked, 0);
    // and: the run as the operator started it stands
    let run = bench
        .runs
        .run_of(LIST)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.cursor, None);
    assert_eq!(
        run.rebuild.started_by,
        StartedBy::Operator {
            account: "account_1".to_owned()
        }
    );
    // and: the walk told nothing over it
    assert_eq!(bench.told().await.len(), 1);
}

fn asked(list: &str, seconds: i64) -> messaging::Message {
    crate::RebuildRequestDTO {
        list: list.to_owned(),
        by: StartedBy::Operator {
            account: "account_1".to_owned(),
        },
        requested_at: clock::at(seconds),
    }
    .message()
}

async fn up_to_date(bench: &Bench, list: Arc<Listed>) -> RebuildLists {
    let chore = bench.chore(list);
    chore.carry_out().await.expect("a round");
    bench.told().await;

    chore
}

#[tokio::test]
async fn a_request_starts_the_rebuild_for_the_operator_and_the_chore_walks_it() {
    // given: a list up to date
    let bench = Bench::new();
    let list = Arc::new(Listed::of(1, &["scene_a"], &["scene_a"]));
    let chore = up_to_date(&bench, list.clone()).await;

    // when: an operator asks for it to be rebuilt
    bench.clock.set(clock::at(20_000));
    chore
        .on_request("start-scene-rebuilds")
        .handle(&asked(LIST, 19_000))
        .await
        .expect("the request is taken");

    // then: the rebuild is told started by the operator
    let told = bench.told().await;
    let started = told.last().expect("told");
    assert_eq!(started.standing, Standing::Running);
    assert_eq!(
        started.started_by,
        StartedBy::Operator {
            account: "account_1".to_owned()
        }
    );
    // and: the next round walks every entry again
    chore.carry_out().await.expect("a round");
    assert_eq!(list.recatalogued(), ["scene_a", "scene_a"]);
}

#[tokio::test]
async fn a_request_heard_again_once_started_starts_nothing_more() {
    // given: a list started by a request, and rebuilt since
    let bench = Bench::new();
    let list = Arc::new(Listed::of(1, &["scene_a"], &[]));
    let chore = up_to_date(&bench, list.clone()).await;
    bench.clock.set(clock::at(20_000));
    let starting = chore.on_request("start-scene-rebuilds");
    starting
        .handle(&asked(LIST, 19_000))
        .await
        .expect("the request is taken");
    chore.carry_out().await.expect("a round");

    // when: the same request is heard again
    starting
        .handle(&asked(LIST, 19_000))
        .await
        .expect("the request is taken");

    // then: no rebuild is running
    let run = bench
        .runs
        .run_of(LIST)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
}

#[tokio::test]
async fn a_request_for_a_list_of_another_feature_changes_nothing() {
    // given: a list up to date
    let bench = Bench::new();
    let chore = up_to_date(&bench, Arc::new(Listed::of(1, &["scene_a"], &[]))).await;

    // when: a list of another feature is asked for
    chore
        .on_request("start-scene-rebuilds")
        .handle(&asked("idea-catalog", 19_000))
        .await
        .expect("the request is taken");

    // then: nothing more is told
    assert_eq!(bench.told().await.len(), 1);
}

fn operator() -> StartedBy {
    StartedBy::Operator {
        account: "account_1".to_owned(),
    }
}

#[tokio::test]
async fn a_rebuild_started_before_a_request_starts_again_no_earlier_than_it() {
    // given: a rebuild walking since before the request
    let bench = Bench::new();
    let list = Arc::new(Listed::of(1, &["scene_a", "scene_b"], &[]));
    let chore = up_to_date(&bench, list).await;
    let mut run = bench.run_of(LIST).await;
    let kept_at = Some(run.rebuild.changes);
    run.start(StartedBy::Automatically, 2, clock::at(10_000));
    run.moved_on(&["scene_a".to_owned()], clock::at(10_001));
    let transactions = InMemoryTransactions::new();
    let mut transaction = transactions.begin().await.expect("beginning");
    bench
        .runs
        .keep(&mut transaction, &run, kept_at)
        .await
        .expect("keeping");
    transaction.finish().await.expect("finishing");

    // when: a request made later than the clock here reads is heard
    chore
        .on_request("start-scene-rebuilds")
        .handle(&asked(LIST, 30_000))
        .await
        .expect("the request is taken");

    // then: the rebuild starts again from the first id
    let run = bench.run_of(LIST).await;
    assert_eq!(run.cursor, None);
    assert_eq!(run.rebuild.started_by, operator());
    // and: it starts at the request, not before it
    assert_eq!(run.rebuild.started_at, Some(clock::at(30_000)));
}

#[tokio::test]
async fn a_copy_of_an_older_shape_waits_and_asks_its_owner_once() {
    // given: a copy never rebuilt
    let bench = Bench::new();
    let chore = bench.copying();

    // when: the chore comes round twice
    chore.carry_out().await.expect("a round");
    chore.carry_out().await.expect("a round");

    // then: the copy is told waiting for its owner, started by itself
    let told = bench.told().await;
    assert_eq!(told.len(), 1);
    assert_eq!(
        told[0].standing,
        Standing::Waiting {
            owner: "projects".to_owned()
        }
    );
    assert_eq!(told[0].started_by, StartedBy::Automatically);
    // and: the owner's restatement is asked for once, at the time the copy started
    assert_eq!(
        bench.asked().await,
        vec![RebuildRequestDTO {
            list: "project-restatement".to_owned(),
            by: StartedBy::Automatically,
            requested_at: clock::at(10_000),
        }]
    );
}

#[tokio::test]
async fn an_operator_asking_for_a_copy_asks_its_owner_for_them() {
    // given: a copy up to date
    let bench = Bench::new();
    let chore = bench.copying();
    chore.carry_out().await.expect("a round");
    finished(&bench, &chore, 10_000).await;

    // when: an operator asks for the copy to be rebuilt
    bench.clock.set(clock::at(20_000));
    chore
        .on_request("start-guest-rebuilds")
        .handle(&asked(COPY, 19_000))
        .await
        .expect("the request is taken");

    // then: the copy waits again, started by the operator
    let run = bench.run_of(COPY).await;
    assert!(matches!(run.rebuild.standing, Standing::Waiting { .. }));
    assert_eq!(run.rebuild.started_by, operator());
    // and: the owner is asked on the operator's behalf
    let asked = bench.asked().await;
    assert_eq!(asked.last().expect("asked").by, operator());
    assert_eq!(asked.last().expect("asked").requested_at, clock::at(20_000));
}

fn restatement(standing: Standing, started_at: i64) -> messaging::Message {
    let mut run = Run::never("project-restatement", &[], "projects", 0);
    run.start(StartedBy::Automatically, 7, clock::at(started_at));
    run.rebuild.standing = standing;
    run.rebuild.done = 7;
    run.rebuild.failed = vec!["project_x".to_owned()];
    run.rebuild.failures = 1;

    run.rebuild.message(clock::at(started_at))
}

async fn finished(bench: &Bench, chore: &RebuildLists, started_at: i64) {
    chore
        .on_restated("finish-guest-copies")
        .handle(&restatement(Standing::UpToDate, started_at))
        .await
        .expect("the restatement is taken");
    bench.told().await;
}

#[tokio::test]
async fn a_finished_restatement_ends_the_copy_with_what_the_owner_told() {
    // given: a copy waiting for its owner
    let bench = Bench::new();
    let chore = bench.copying();
    chore.carry_out().await.expect("a round");

    // when: the owner's restatement finished, started when the copy asked
    finished(&bench, &chore, 10_000).await;

    // then: the copy is up to date, of the shape wanted
    let run = bench.run_of(COPY).await;
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.shape_kept, Some(1));
    // and: it counts what the owner told, and the ids it could not tell
    assert_eq!(run.rebuild.done, 7);
    assert_eq!(run.rebuild.failures, 1);
    assert_eq!(run.rebuild.failed, ["project_x"]);
    assert_eq!(
        bench.told().await.last().expect("told").standing,
        Standing::UpToDate
    );
    // and: the same restatement heard again changes nothing more
    let told = bench.told().await.len();
    finished(&bench, &chore, 10_000).await;
    assert_eq!(bench.told().await.len(), told);
}

#[tokio::test]
async fn a_restatement_that_runs_or_began_before_the_copy_asked_leaves_it_waiting() {
    // given: a copy waiting for its owner since it asked
    let bench = Bench::new();
    let chore = bench.copying();
    chore.carry_out().await.expect("a round");
    let finishing = chore.on_restated("finish-guest-copies");

    // when: a restatement still running, and one finished that began earlier, are heard
    finishing
        .handle(&restatement(Standing::Running, 10_000))
        .await
        .expect("the restatement is taken");
    finishing
        .handle(&restatement(Standing::UpToDate, 9_000))
        .await
        .expect("the restatement is taken");

    // then: the copy still waits
    let run = bench.run_of(COPY).await;
    assert!(matches!(run.rebuild.standing, Standing::Waiting { .. }));
}

#[tokio::test]
async fn each_round_measures_a_list_up_to_date_and_a_waiting_copy_as_fine_now() {
    // given: a recorder that measures
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let measured = recorder.handle();
    let _measuring = metrics::set_default_local_recorder(&recorder);
    // and: a list and a copy, each of an older shape
    let bench = Bench::new();
    let list = Arc::new(Listed::of(1, &["scene_a", "scene_b"], &[]));
    let copying = bench.copying();

    // when: both chores come round, the copy starting to wait
    bench.chore(list).carry_out().await.expect("a round");
    copying.carry_out().await.expect("a round");
    // and: they come round again a while later
    bench.clock.set(clock::at(10_600));
    copying.carry_out().await.expect("a round");

    // then: the list is measured up to date, rebuilt whole and fine when it was looked at
    let rendered = measured.render();
    for line in [
        "weaveling_rebuild_done{feature=\"scenes\",list=\"scene-catalog\"} 2",
        "weaveling_rebuild_about{feature=\"scenes\",list=\"scene-catalog\"} 2",
        "weaveling_rebuild_running{feature=\"scenes\",list=\"scene-catalog\"} 0",
        "weaveling_rebuild_fine_timestamp_seconds{feature=\"scenes\",list=\"scene-catalog\"} 10000",
        // and: the copy is measured waiting, not walking, and fine when it was looked at, as its owner walks
        "weaveling_rebuild_running{feature=\"guests\",list=\"guest-project-names\"} 0",
        "weaveling_rebuild_waiting{feature=\"guests\",list=\"guest-project-names\"} 1",
        "weaveling_rebuild_fine_timestamp_seconds{feature=\"guests\",list=\"guest-project-names\"} 10600",
    ] {
        assert!(rendered.contains(line), "{line} is missing from {rendered}");
    }
}

#[tokio::test]
async fn a_shape_raised_while_a_run_goes_on_starts_it_again() {
    // given: a run of shape 1 half way through a list longer than a round walks
    let bench = Bench::new();
    up_to_date(&bench, Arc::new(Listed::of(0, &[], &[]))).await;
    let mut run = bench.run_of(LIST).await;
    let kept_at = Some(run.rebuild.changes);
    run.rebuild.shape_wanted = 1;
    run.start(StartedBy::Automatically, 2, clock::at(10_000));
    run.moved_on(&["scene_a".to_owned()], clock::at(10_001));
    let transactions = InMemoryTransactions::new();
    let mut transaction = transactions.begin().await.expect("beginning");
    bench
        .runs
        .keep(&mut transaction, &run, kept_at)
        .await
        .expect("keeping");
    transaction.finish().await.expect("finishing");

    // when: a version wanting shape 2 comes round
    let raised = Arc::new(Listed::of(2, &["scene_a", "scene_b"], &[]));
    bench
        .chore(raised.clone())
        .carry_out()
        .await
        .expect("a round");

    // then: it walked again from the first id, so no entry keeps what the older code wrote
    assert_eq!(raised.recatalogued(), ["scene_a", "scene_b"]);
    // and: the list is of shape 2
    assert_eq!(bench.run_of(LIST).await.rebuild.shape_kept, Some(2));
}

#[tokio::test]
async fn an_older_build_leaves_a_run_of_a_newer_shape_alone() {
    // given: a list rebuilt to shape 2 by a newer build
    let bench = Bench::new();
    up_to_date(&bench, Arc::new(Listed::of(2, &["scene_a"], &[]))).await;
    let told = bench.told().await.len();

    // when: an older build, knowing only shape 1, comes round
    let older = Arc::new(Listed::of(1, &["scene_a"], &[]));
    bench
        .chore(older.clone())
        .carry_out()
        .await
        .expect("a round");

    // then: it walks nothing and tells nothing
    assert!(older.recatalogued().is_empty());
    assert_eq!(bench.told().await.len(), told);
    // and: the shape wanted stays the newer one
    assert_eq!(bench.run_of(LIST).await.rebuild.shape_wanted, 2);
}
