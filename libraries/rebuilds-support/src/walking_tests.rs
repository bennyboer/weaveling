use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chores::Chore;
use clock::FixedClock;
use messaging::FakePublisher;
use outbox::{InMemoryOutbox, Outbox};
use transactions::InMemoryTransactions;

use crate::{
    Failed, InMemoryRebuildRuns, Keeping, ListRebuild, Rebuild, RebuildLists, RebuildRuns,
    Standing, StartedBy,
};

const LIST: &str = "scene-catalog";

struct Listed {
    shape: u32,
    streams: BTreeSet<String>,
    kept: Mutex<BTreeSet<String>>,
    recatalogued: Mutex<Vec<String>>,
    failing: BTreeSet<String>,
}

impl Listed {
    fn of(shape: u32, streams: &[&str], kept: &[&str]) -> Self {
        Self {
            shape,
            streams: streams.iter().map(|each| (*each).to_owned()).collect(),
            kept: Mutex::new(kept.iter().map(|each| (*each).to_owned()).collect()),
            recatalogued: Mutex::new(Vec::new()),
            failing: BTreeSet::new(),
        }
    }

    fn failing_at(mut self, id: &str) -> Self {
        self.failing.insert(id.to_owned());
        self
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

    fn chore(&self, list: Arc<Listed>) -> RebuildLists {
        RebuildLists::of(
            "rebuild-scene-lists",
            "scenes",
            vec![list],
            Keeping {
                runs: self.runs.clone(),
                transactions: Arc::new(InMemoryTransactions::new()),
                outbox: self.outbox.clone(),
                clock: self.clock.clone(),
            },
        )
    }

    async fn told(&self) -> Vec<ListRebuild> {
        self.outbox.deliver(100).await.expect("delivering");

        self.heard
            .heard()
            .iter()
            .map(|message| ListRebuild::in_message(message).expect("a rebuild told"))
            .collect()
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
