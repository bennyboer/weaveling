use std::error::Error;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::{ListRebuildDTO, Standing, StartedBy};

/// The most failed ids a run keeps to tell. Those past it are only counted.
pub const MOST_FAILED_TOLD: usize = 20;

/// The rebuild of one list as its feature keeps it: what it tells, and where the walk through its ids stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub rebuild: ListRebuildDTO,
    /// The last id the walk handled, or none before it starts.
    pub cursor: Option<String>,
}

#[derive(Debug, Error)]
pub enum RunsError {
    #[error("the rebuilds of the lists could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl RunsError {
    /// The backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// The rebuilds of a feature's lists, one run for each list, kept in the feature's own database.
///
/// Personal data: the account of an operator who started a run. A run also keeps the ids of entries that failed.
/// Kept so that a rebuild goes on where it stopped, and an older shape is found.
/// Cleaned up: never. A feature has a run for each of its lists, a handful of rows.
/// An operator's account stays until a later run of the list takes its place.
#[async_trait]
pub trait RebuildRuns: Send + Sync {
    /// The run of a list, or none if the list was never rebuilt nor told.
    async fn run_of(&self, list: &str) -> Result<Option<Run>, RunsError>;

    /// Keeps the run of its list in place of the one kept before, if that one still had `kept_at` changes.
    /// With `kept_at` none, the run is kept only if none was kept yet.
    /// Tells whether it kept it, so a run changed meanwhile is not overwritten.
    async fn keep(
        &self,
        transaction: &mut Transaction,
        run: &Run,
        kept_at: Option<u64>,
    ) -> Result<bool, RunsError>;
}

impl Run {
    /// The run of a list that was never rebuilt, so of shape 0.
    pub fn never(named: &str, listeners: &[&str], feature: &str, shape: u32) -> Self {
        Self {
            rebuild: ListRebuildDTO {
                list: named.to_owned(),
                listeners: listeners.iter().map(|each| (*each).to_owned()).collect(),
                feature: feature.to_owned(),
                shape_kept: None,
                shape_wanted: shape,
                standing: Standing::UpToDate,
                started_at: None,
                started_by: StartedBy::Nobody,
                finished_at: None,
                moved_at: None,
                done: 0,
                about: 0,
                failed: Vec::new(),
                failures: 0,
                changes: 0,
            },
            cursor: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.rebuild.standing == Standing::Running
    }

    /// Whether the rebuild runs, or waits for the owner of a copy.
    pub fn is_going_on(&self) -> bool {
        self.rebuild.is_running()
    }

    /// Whether the list was last rebuilt to an older shape than the one wanted.
    /// A list never rebuilt counts as shape 0.
    pub fn is_of_an_older_shape(&self) -> bool {
        self.rebuild.shape_kept.unwrap_or(0) < self.rebuild.shape_wanted
    }

    /// Starts the walk from the first id, forgetting what the last run did.
    pub fn start(&mut self, by: StartedBy, about: u64, now: OffsetDateTime) {
        self.rebuild.standing = Standing::Running;
        self.rebuild.started_at = Some(now);
        self.rebuild.started_by = by;
        self.rebuild.finished_at = None;
        self.rebuild.moved_at = Some(now);
        self.rebuild.done = 0;
        self.rebuild.about = about;
        self.rebuild.failed.clear();
        self.rebuild.failures = 0;
        self.cursor = None;
    }

    /// Starts a copy's rebuild, which waits for its owner to tell everything again.
    pub fn wait(&mut self, by: StartedBy, owner: &str, now: OffsetDateTime) {
        self.start(by, 0, now);
        self.rebuild.standing = Standing::Waiting {
            owner: owner.to_owned(),
        };
    }

    /// Ends a copy's rebuild, once its owner told everything again.
    /// It counts what the owner told, and the ids the owner could not tell.
    pub fn restated(&mut self, by_owner: &ListRebuildDTO, now: OffsetDateTime) {
        self.rebuild.done = by_owner.done;
        self.rebuild.failed = by_owner.failed.clone();
        self.rebuild.failures = by_owner.failures;
        self.finish(now);
    }

    /// Notes that the walk handled these ids, up to the last of them.
    pub fn moved_on(&mut self, handled: &[String], now: OffsetDateTime) {
        if let Some(last) = handled.last() {
            self.cursor = Some(last.clone());
        }
        self.rebuild.done += handled.len() as u64;
        self.rebuild.about = self.rebuild.about.max(self.rebuild.done);
        self.rebuild.moved_at = Some(now);
    }

    /// Notes an id whose entry could not be rebuilt.
    pub fn failed(&mut self, id: &str) {
        self.rebuild.failures += 1;
        if self.rebuild.failed.len() < MOST_FAILED_TOLD {
            self.rebuild.failed.push(id.to_owned());
        }
    }

    /// Ends the walk: the list is of the shape wanted now.
    pub fn finish(&mut self, now: OffsetDateTime) {
        self.rebuild.standing = Standing::UpToDate;
        self.rebuild.finished_at = Some(now);
        self.rebuild.shape_kept = Some(self.rebuild.shape_wanted);
        self.rebuild.about = self.rebuild.done;
        self.cursor = None;
    }

    /// Counts up the changes, past every change before, even one made before a clock was set back.
    pub fn count_change(&mut self, now: OffsetDateTime) {
        let micros = u64::try_from(clock::in_microseconds(now)).unwrap_or(0);
        self.rebuild.changes = (self.rebuild.changes + 1).max(micros);
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_list_never_rebuilt_is_of_an_older_shape_than_the_first() {
        // given: a list never rebuilt, wanted at shape 1
        let run = Run::never("scene-catalog", &["catalogue-scene"], "scenes", 1);

        // expect: it counts as shape 0, older than wanted
        assert!(run.is_of_an_older_shape());
        // and: one rebuilt to shape 1 is not
        let mut rebuilt = run;
        rebuilt.rebuild.shape_kept = Some(1);
        assert!(!rebuilt.is_of_an_older_shape());
    }

    #[test]
    fn a_walk_counts_what_it_handled_and_keeps_only_the_first_failures() {
        // given: a run started
        let now = datetime!(2026-12-30 10:00 UTC);
        let mut run = Run::never("scene-catalog", &["catalogue-scene"], "scenes", 2);
        run.start(StartedBy::Automatically, 10, now);

        // when: it handles some ids, many of which failed
        run.moved_on(&["scene_a".to_owned(), "scene_b".to_owned()], now);
        for each in 0..(MOST_FAILED_TOLD + 5) {
            run.failed(&format!("scene_{each}"));
        }

        // then: it goes on after the last id it handled
        assert_eq!(run.cursor.as_deref(), Some("scene_b"));
        assert_eq!(run.rebuild.done, 2);
        // and: every failure is counted, but only the first are named
        assert_eq!(run.rebuild.failures, (MOST_FAILED_TOLD + 5) as u64);
        assert_eq!(run.rebuild.failed.len(), MOST_FAILED_TOLD);
    }

    #[test]
    fn a_finished_run_is_of_the_shape_wanted_and_starts_again_from_the_first_id() {
        // given: a run that handled some ids
        let now = datetime!(2026-12-30 10:00 UTC);
        let mut run = Run::never("scene-catalog", &["catalogue-scene"], "scenes", 2);
        run.start(StartedBy::Automatically, 10, now);
        run.moved_on(&["scene_a".to_owned()], now);

        // when: it finishes
        run.finish(now);

        // then: the list is of the shape wanted, and up to date
        assert_eq!(run.rebuild.shape_kept, Some(2));
        assert_eq!(run.rebuild.standing, Standing::UpToDate);
        // and: how many there are is what it handled
        assert_eq!(run.rebuild.about, 1);
        assert_eq!(run.cursor, None);
    }

    #[test]
    fn each_telling_counts_past_the_one_before_even_with_the_clock_set_back() {
        // given: a run changed once
        let mut run = Run::never("scene-catalog", &["catalogue-scene"], "scenes", 1);
        run.count_change(datetime!(2026-12-30 10:00 UTC));
        let first = run.rebuild.changes;

        // when: it changes again at an earlier time
        run.count_change(datetime!(2026-12-30 09:00 UTC));

        // then: it still counts up
        assert_eq!(run.rebuild.changes, first + 1);
    }
}
