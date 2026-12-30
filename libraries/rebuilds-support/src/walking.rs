use std::collections::HashSet;
use std::error::Error;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chores::Chore;
use clock::Clock;
use outbox::{Origin, Outbox};
use transactions::{Transaction, Transactions};

use crate::{Failed, Rebuild, RebuildRuns, Run, StartedBy};

/// How often a feature looks at its lists, and how long one look at most walks.
pub const LOOKED_AT_EVERY: Duration = Duration::from_secs(10);
pub const WALKED_FOR_AT_MOST: Duration = Duration::from_secs(5);

/// How many ids a step of the walk takes on.
pub const IDS_EACH_STEP: u64 = 100;

const ORIGIN: &str = "rebuild";

/// The chore that rebuilds a feature's lists.
///
/// Each round it looks at every list of the feature.
/// A list of an older shape than the one wanted starts a rebuild by itself.
/// A list being rebuilt is walked on, step by step, until the round has walked long enough.
/// A list that changed, and every list once after the instance started, is told as `list-rebuild.changed`.
pub struct RebuildLists {
    named: &'static str,
    feature: &'static str,
    lists: Vec<Arc<dyn Rebuild>>,
    runs: Arc<dyn RebuildRuns>,
    transactions: Arc<dyn Transactions>,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
    told_since_started: Mutex<HashSet<&'static str>>,
}

/// Where the rebuilds of a feature are kept and told.
pub struct Keeping {
    pub runs: Arc<dyn RebuildRuns>,
    pub transactions: Arc<dyn Transactions>,
    pub outbox: Arc<dyn Outbox>,
    pub clock: Arc<dyn Clock>,
}

impl RebuildLists {
    pub fn of(
        named: &'static str,
        feature: &'static str,
        lists: Vec<Arc<dyn Rebuild>>,
        keeping: Keeping,
    ) -> Self {
        Self {
            named,
            feature,
            lists,
            runs: keeping.runs,
            transactions: keeping.transactions,
            outbox: keeping.outbox,
            clock: keeping.clock,
            told_since_started: Mutex::new(HashSet::new()),
        }
    }

    async fn look_at(&self, list: &dyn Rebuild) -> Result<u64, Failed> {
        let named = list.named();
        let mut run = self
            .runs
            .run_of(named)
            .await?
            .unwrap_or_else(|| Run::never(named, list.listeners(), self.feature, list.shape()));
        let mut changed = self.is_told_first(named);
        if run.rebuild.shape_wanted != list.shape() {
            run.rebuild.shape_wanted = list.shape();
            changed = true;
        }
        if !run.is_running() && run.is_of_an_older_shape() {
            run.start(
                StartedBy::Automatically,
                list.about().await?,
                self.clock.now(),
            );
            changed = true;
        }
        let mut walked = 0;
        if run.is_running() {
            walked = self.walk(list, &mut run).await?;
            changed = true;
        }
        if changed {
            self.tell(&mut run).await?;
        }

        Ok(walked)
    }

    fn is_told_first(&self, named: &'static str) -> bool {
        self.told_since_started
            .lock()
            .expect("the lists told lock poisoned")
            .insert(named)
    }

    async fn walk(&self, list: &dyn Rebuild, run: &mut Run) -> Result<u64, Failed> {
        let until = runtime::Instant::now() + WALKED_FOR_AT_MOST;
        let mut walked = 0;

        while run.is_running() && runtime::Instant::now() < until {
            let after = run.cursor.clone();
            let streams = list.streams_after(after.as_deref(), IDS_EACH_STEP).await?;
            let kept = list.kept_after(after.as_deref(), IDS_EACH_STEP).await?;
            let (step, last) = crate::walking::next_step(streams, kept, IDS_EACH_STEP);
            for id in &step {
                if let Err(failure) = list.recatalogue(id).await {
                    tracing::warn!(list = list.named(), id, error = %failure, "an entry could not be rebuilt");
                    run.failed(id);
                }
            }
            let now = self.clock.now();
            run.moved_on(&step, now);
            walked += step.len() as u64;
            if last {
                run.finish(now);
            } else {
                self.keep(run, None).await?;
            }
        }

        Ok(walked)
    }

    async fn tell(&self, run: &mut Run) -> Result<(), Failed> {
        let now = self.clock.now();
        run.count_change(now);
        let message = run.rebuild.message(now);

        self.keep(run, Some(&message)).await
    }

    async fn keep(&self, run: &Run, changed: Option<&messaging::Message>) -> Result<(), Failed> {
        let mut transaction: Transaction = self.transactions.begin().await?;
        self.runs.keep(&mut transaction, run).await?;
        if let Some(changed) = changed {
            self.outbox
                .enqueue_within(
                    &mut transaction,
                    Origin::unversioned(&run.rebuild.list, ORIGIN),
                    changed,
                )
                .await?;
        }
        transaction.finish().await?;

        Ok(())
    }
}

#[async_trait]
impl Chore for RebuildLists {
    fn named(&self) -> &'static str {
        self.named
    }

    fn every(&self) -> Duration {
        LOOKED_AT_EVERY
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let mut walked = 0;
        let mut first_failure = None;

        for list in &self.lists {
            match self.look_at(list.as_ref()).await {
                Ok(each) => walked += each,
                Err(failure) => {
                    tracing::warn!(list = list.named(), error = %failure, "a list could not be rebuilt this round");
                    first_failure.get_or_insert(failure);
                }
            }
        }

        match first_failure {
            Some(failure) => Err(failure),
            None => Ok(walked),
        }
    }
}

/// The ids of the next step, from the streams and the entries found after the cursor, and whether it is the last.
///
/// Both come in the order of their bytes, at most `at_most` of each.
/// An id past the last of a full page may have a stream or an entry not yet found, so the step stops at it.
fn next_step(streams: Vec<String>, kept: Vec<String>, at_most: u64) -> (Vec<String>, bool) {
    let full = |found: &Vec<String>| found.len() as u64 >= at_most;
    let bound = [&streams, &kept]
        .into_iter()
        .filter(|found| full(found))
        .filter_map(|found| found.last().cloned())
        .min();
    let mut step: Vec<String> = streams.into_iter().chain(kept).collect();
    step.sort();
    step.dedup();
    if let Some(bound) = &bound {
        step.retain(|id| id <= bound);
    }

    (step, bound.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(named: &[&str]) -> Vec<String> {
        named.iter().map(|each| (*each).to_owned()).collect()
    }

    #[test]
    fn a_step_takes_every_id_once_when_both_pages_are_short() {
        // given: streams and entries, some of them both
        let streams = ids(&["a", "c"]);
        let kept = ids(&["b", "c"]);

        // when: the next step is found
        let (step, last) = next_step(streams, kept, 3);

        // then: it takes each id once, in order
        assert_eq!(step, ids(&["a", "b", "c"]));
        // and: it is the last
        assert!(last);
    }

    #[test]
    fn a_step_stops_at_the_end_of_a_full_page() {
        // given: a full page of streams, and entries reaching past it
        let streams = ids(&["a", "b"]);
        let kept = ids(&["a", "c"]);

        // when: the next step is found
        let (step, last) = next_step(streams, kept, 2);

        // then: it stops at the last stream found, as a stream after it may not be found yet
        assert_eq!(step, ids(&["a", "b"]));
        // and: it is not the last
        assert!(!last);
    }

    #[test]
    fn a_step_stops_at_the_earlier_end_of_two_full_pages() {
        // given: two full pages
        let streams = ids(&["a", "d"]);
        let kept = ids(&["b", "c"]);

        // expect: the step stops at the earlier end
        assert_eq!(next_step(streams, kept, 2), (ids(&["a", "b", "c"]), false));
    }

    #[test]
    fn nothing_left_is_the_last_step() {
        // expect: no ids is the last step
        assert_eq!(next_step(Vec::new(), Vec::new(), 2), (Vec::new(), true));
    }
}
