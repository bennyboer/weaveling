use std::collections::HashSet;
use std::error::Error;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chores::Chore;
use clock::Clock;
use outbox::{Origin, Outbox};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::{
    Failed, FinishRestatedCopiesListener, Rebuild, RebuildRequestDTO, RebuildRuns, RestatedCopy,
    Run, StartRequestedRebuildsListener, StartedBy,
};

/// How often a feature looks at its lists, and how long one round at most walks, all lists together.
pub const LOOKED_AT_EVERY: Duration = Duration::from_secs(10);
pub const WALKED_FOR_AT_MOST: Duration = Duration::from_secs(5);

/// How many ids a step of the walk takes on.
pub const IDS_EACH_STEP: u64 = 100;

const ORIGIN: &str = "rebuild";

const REQUEST: &str = "rebuild-request";

/// The chore that rebuilds a feature's lists.
///
/// Each round it looks at every list of the feature.
/// A list of an older shape than the one wanted starts a rebuild by itself.
/// A shape raised while a run goes on starts it again, so no entry keeps what older code wrote.
/// A run wanting a newer shape than the code knows is left to the newer build.
/// A list being rebuilt is walked on, step by step, until the round has walked long enough.
/// A list that changed, and every list once after the instance started, is told as `list-rebuild.changed`.
/// A run changed meanwhile, as by an operator starting it again, is left for the next round.
/// A copy of an older shape asks its owner to tell everything again, and waits.
/// A copy names no listeners, so its rebuild settles no refusals: the owner tells only what still exists,
/// so what a refused message would have removed may stay.
/// Each round measures every list it looked at, and each change told is logged.
pub struct RebuildLists {
    named: &'static str,
    feature: &'static str,
    lists: Vec<Arc<dyn Rebuild>>,
    copies: Vec<Arc<dyn RestatedCopy>>,
    stores: RebuildStores,
    told_since_started: Mutex<HashSet<&'static str>>,
}

/// Where the rebuilds of a feature are kept and told.
#[derive(Clone)]
pub struct RebuildStores {
    pub runs: Arc<dyn RebuildRuns>,
    pub transactions: Arc<dyn Transactions>,
    pub outbox: Arc<dyn Outbox>,
    pub clock: Arc<dyn Clock>,
}

/// A run as it was read, and how many changes it had then, so it is kept only if nobody changed it since.
pub(crate) struct Held {
    pub(crate) run: Run,
    kept_at: Option<u64>,
}

impl RebuildStores {
    /// The run of a list, or a run never begun if none is kept.
    pub(crate) async fn held(
        &self,
        named: &str,
        listeners: &[&str],
        feature: &str,
        shape: u32,
    ) -> Result<Held, Failed> {
        let kept = self.runs.run_of(named).await?;
        let kept_at = kept.as_ref().map(|run| run.rebuild.changes);

        Ok(Held {
            run: kept.unwrap_or_else(|| Run::never(named, listeners, feature, shape)),
            kept_at,
        })
    }

    /// Starts the rebuild of a copy: it waits, and its owner is asked to tell everything again.
    /// Tells whether it was kept, so a run changed meanwhile is not overwritten.
    pub(crate) async fn wait_for_owner(
        &self,
        held: &mut Held,
        copy: &dyn RestatedCopy,
        by: StartedBy,
        at: OffsetDateTime,
    ) -> Result<bool, Failed> {
        held.run.wait(by, copy.owner(), at);
        let request = RebuildRequestDTO {
            list: copy.restatement().to_owned(),
            by: held.run.rebuild.started_by.clone(),
            requested_at: at,
        };

        self.keep_asking(held, true, Some(&request)).await
    }

    /// Keeps the run, as a change told or quietly, unless it changed since it was read.
    /// Every keep counts a change, so two instances walking the same run cannot both keep it.
    /// Tells whether it kept it.
    pub(crate) async fn keep(&self, held: &mut Held, telling: bool) -> Result<bool, Failed> {
        self.keep_asking(held, telling, None).await
    }

    async fn keep_asking(
        &self,
        held: &mut Held,
        telling: bool,
        asking: Option<&RebuildRequestDTO>,
    ) -> Result<bool, Failed> {
        let now = self.clock.now();
        held.run.count_change(now);
        let mut transaction: Transaction = self.transactions.begin().await?;
        if !self
            .runs
            .keep(&mut transaction, &held.run, held.kept_at)
            .await?
        {
            return Ok(false);
        }
        if telling {
            let rebuild = &held.run.rebuild;
            tracing::info!(
                list = rebuild.list,
                feature = rebuild.feature,
                standing = ?rebuild.standing,
                done = rebuild.done,
                about = rebuild.about,
                failures = rebuild.failures,
                "a list's rebuild changed"
            );
            self.outbox
                .enqueue_within(
                    &mut transaction,
                    Origin::unversioned(&held.run.rebuild.list, ORIGIN),
                    &held.run.rebuild.message(now),
                )
                .await?;
        }
        if let Some(request) = asking {
            self.outbox
                .enqueue_within(
                    &mut transaction,
                    Origin::unversioned(&request.list, REQUEST),
                    &request.message(),
                )
                .await?;
        }
        transaction.finish().await?;
        held.kept_at = Some(held.run.rebuild.changes);

        Ok(true)
    }
}

impl RebuildLists {
    pub fn of(
        named: &'static str,
        feature: &'static str,
        lists: Vec<Arc<dyn Rebuild>>,
        stores: RebuildStores,
    ) -> Self {
        Self {
            named,
            feature,
            lists,
            copies: Vec::new(),
            stores,
            told_since_started: Mutex::new(HashSet::new()),
        }
    }

    /// The copies of what other features own, which the feature keeps besides its lists.
    pub fn copying(mut self, copies: Vec<Arc<dyn RestatedCopy>>) -> Self {
        self.copies = copies;
        self
    }

    /// The listener that starts a rebuild of one of these lists or copies when it is asked for.
    pub fn on_request(&self, named: &'static str) -> StartRequestedRebuildsListener {
        StartRequestedRebuildsListener::of(
            named,
            self.feature,
            self.lists.clone(),
            self.copies.clone(),
            self.stores.clone(),
        )
    }

    /// The listener that ends the rebuild of these copies once their owner told everything again.
    pub fn on_restated(&self, named: &'static str) -> FinishRestatedCopiesListener {
        FinishRestatedCopiesListener::of(
            named,
            self.feature,
            self.copies.clone(),
            self.stores.clone(),
        )
    }

    async fn look_at_copy(&self, copy: &dyn RestatedCopy) -> Result<(), Failed> {
        let mut held = self
            .stores
            .held(copy.named(), &[], self.feature, copy.shape())
            .await?;
        let Some(shape_raised) = crate::walking::shape_wanted(&mut held, copy.shape()) else {
            return Ok(());
        };
        let starting = shape_raised && held.run.is_going_on()
            || !held.run.is_going_on() && held.run.is_of_an_older_shape();
        if starting {
            let now = self.stores.clock.now();
            if self
                .stores
                .wait_for_owner(&mut held, copy, StartedBy::Automatically, now)
                .await?
            {
                self.was_told(copy.named());
            }
        } else if shape_raised || self.is_told_first(copy.named()) {
            self.keep_telling(copy.named(), &mut held).await?;
        }
        crate::measuring::measure(&held.run, self.stores.clock.now());

        Ok(())
    }

    async fn look_at(&self, list: &dyn Rebuild, until: runtime::Instant) -> Result<u64, Failed> {
        let mut held = self
            .stores
            .held(list.named(), list.listeners(), self.feature, list.shape())
            .await?;
        let Some(shape_raised) = crate::walking::shape_wanted(&mut held, list.shape()) else {
            return Ok(0);
        };
        let mut changed = shape_raised || self.is_told_first(list.named());
        let starting = shape_raised && held.run.is_going_on()
            || !held.run.is_going_on() && held.run.is_of_an_older_shape();
        if starting {
            let about = list.about().await?;
            held.run
                .start(StartedBy::Automatically, about, self.stores.clock.now());
            changed = true;
        }
        let mut walked = 0;
        if held.run.is_running() {
            let Some(each) = self.walk(list, &mut held, until).await? else {
                return Ok(0);
            };
            walked = each;
            changed = changed || each > 0 || !held.run.is_running();
        }
        if changed {
            self.keep_telling(list.named(), &mut held).await?;
        }
        crate::measuring::measure(&held.run, self.stores.clock.now());

        Ok(walked)
    }

    /// Keeps the run as a change told, and notes the list as told since the instance started if it was kept.
    async fn keep_telling(&self, named: &'static str, held: &mut Held) -> Result<(), Failed> {
        if self.stores.keep(held, true).await? {
            self.was_told(named);
        }

        Ok(())
    }

    fn is_told_first(&self, named: &'static str) -> bool {
        !self
            .told_since_started
            .lock()
            .expect("the lists told lock poisoned")
            .contains(named)
    }

    fn was_told(&self, named: &'static str) {
        self.told_since_started
            .lock()
            .expect("the lists told lock poisoned")
            .insert(named);
    }

    /// Walks the run on until `until`, and tells how many ids it walked, or nothing if the run changed meanwhile.
    async fn walk(
        &self,
        list: &dyn Rebuild,
        held: &mut Held,
        until: runtime::Instant,
    ) -> Result<Option<u64>, Failed> {
        let mut walked = 0;

        while held.run.is_running() && runtime::Instant::now() < until {
            let after = held.run.cursor.clone();
            let streams = list.streams_after(after.as_deref(), IDS_EACH_STEP).await?;
            let kept = list.kept_after(after.as_deref(), IDS_EACH_STEP).await?;
            let (step, last) = crate::walking::next_step(streams, kept, IDS_EACH_STEP);
            for id in &step {
                if let Err(failure) = list.recatalogue(id).await {
                    tracing::warn!(list = list.named(), id, error = %failure, "an entry could not be rebuilt");
                    held.run.failed(id);
                }
            }
            let now = self.stores.clock.now();
            held.run.moved_on(&step, now);
            walked += step.len() as u64;
            if last {
                held.run.finish(now);
            } else if !self.stores.keep(held, false).await? {
                return Ok(None);
            }
        }

        Ok(Some(walked))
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
        let until = runtime::Instant::now() + WALKED_FOR_AT_MOST;
        let mut walked = 0;
        let mut first_failure = None;

        for list in &self.lists {
            match self.look_at(list.as_ref(), until).await {
                Ok(each) => walked += each,
                Err(failure) => {
                    tracing::warn!(list = list.named(), error = %failure, "a list could not be rebuilt this round");
                    first_failure.get_or_insert(failure);
                }
            }
        }

        for copy in &self.copies {
            if let Err(failure) = self.look_at_copy(copy.as_ref()).await {
                tracing::warn!(list = copy.named(), error = %failure, "a copy could not be rebuilt this round");
                first_failure.get_or_insert(failure);
            }
        }

        match first_failure {
            Some(failure) => Err(failure),
            None => Ok(walked),
        }
    }
}

/// Sets the shape wanted from the shape of the code running, and tells whether it raised it.
/// A run that wants a newer shape than this code knows is left alone, as a newer build is rolling out:
/// it tells none then, so the older build neither lowers the shape nor walks with its older code.
fn shape_wanted(held: &mut Held, shape: u32) -> Option<bool> {
    let wanted = held.run.rebuild.shape_wanted;
    if wanted > shape {
        return None;
    }
    held.run.rebuild.shape_wanted = shape;

    Some(wanted < shape)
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
