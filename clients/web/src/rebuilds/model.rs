use time::{Duration, OffsetDateTime};

/// How the rebuild of one list stands, as the feature keeping the list tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rebuild {
    pub listener: String,
    pub feature: String,
    /// The shape the list was last rebuilt to, or none if it never was.
    pub shape_kept: Option<u32>,
    /// The shape the list has in the version running now.
    pub shape_wanted: u32,
    pub standing: Standing,
    pub started_at: Option<OffsetDateTime>,
    pub started_by: StartedBy,
    pub finished_at: Option<OffsetDateTime>,
    /// How many entries are rebuilt so far, and about how many there are in all.
    pub done: u64,
    pub about: u64,
    /// The entries that could not be rebuilt, named by their ids, and how many failed in all.
    pub failed: Vec<String>,
    pub failures: u64,
    /// A rebuild that runs but has not moved on for a while.
    pub stuck: bool,
}

#[cfg_attr(not(test), expect(dead_code, reason = "told by the server from R3 on"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    UpToDate,
    Running,
    /// Waiting for the feature that owns what the list copies to tell it all again.
    Waiting {
        owner: String,
    },
}

#[expect(dead_code, reason = "told by the server from R3 on")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartedBy {
    Nobody,
    Automatically,
    Operator(String),
}

/// What the status bar needs to know of the rebuilds: how many lists are rebuilt now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RebuildsSummary {
    pub running: usize,
}

impl Rebuild {
    /// Whether the list is shown unfolded: while it is rebuilt or waits, or when its last run failed somewhere.
    pub fn needs_a_look(&self) -> bool {
        self.standing != Standing::UpToDate || self.failures > 0 || self.stuck
    }

    /// About how long the rebuild still takes, from how fast it went so far.
    /// Nothing while it runs too briefly to tell, or when it is not running.
    pub fn time_left(&self, now: OffsetDateTime) -> Option<Duration> {
        if self.standing != Standing::Running || self.done == 0 {
            return None;
        }
        let gone = now - self.started_at?;
        if gone <= Duration::ZERO {
            return None;
        }
        let left = self.about.saturating_sub(self.done);
        let per_entry = gone / self.done as f64;

        Some(per_entry * left as f64)
    }

    /// How far the rebuild is, in percent, never more than all of it.
    pub fn percent_done(&self) -> u64 {
        if self.about == 0 {
            return 0;
        }

        (self.done.saturating_mul(100) / self.about).min(100)
    }
}

/// The lists by the feature that keeps them, the features in the order they come first.
pub fn by_feature(rebuilds: &[Rebuild]) -> Vec<(String, Vec<Rebuild>)> {
    let mut features: Vec<(String, Vec<Rebuild>)> = Vec::new();
    for rebuild in rebuilds {
        match features
            .iter_mut()
            .find(|(feature, _)| feature == &rebuild.feature)
        {
            Some((_, lists)) => lists.push(rebuild.clone()),
            None => features.push((rebuild.feature.clone(), vec![rebuild.clone()])),
        }
    }

    features
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(done: u64, about: u64, started_at: i64) -> Rebuild {
        Rebuild {
            listener: "catalogue-scene".to_owned(),
            feature: "scenes".to_owned(),
            shape_kept: Some(3),
            shape_wanted: 4,
            standing: Standing::Running,
            started_at: Some(clock_at(started_at)),
            started_by: StartedBy::Automatically,
            finished_at: None,
            done,
            about,
            failed: Vec::new(),
            failures: 0,
            stuck: false,
        }
    }

    fn clock_at(seconds: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(seconds).expect("a moment in range")
    }

    #[test]
    fn the_time_left_follows_how_fast_the_rebuild_went_so_far() {
        // given: a quarter rebuilt in ten minutes
        let rebuild = running(250, 1_000, 0);

        // when: the time left is asked ten minutes after it started
        let left = rebuild.time_left(clock_at(600));

        // then: the rest takes thirty minutes more
        assert_eq!(left, Some(Duration::minutes(30)));
    }

    #[test]
    fn no_time_left_is_told_before_anything_was_rebuilt_or_while_nothing_runs() {
        // expect: nothing while no entry was rebuilt yet
        assert_eq!(running(0, 1_000, 0).time_left(clock_at(600)), None);
        // and: nothing for a list that is up to date
        let up_to_date = Rebuild {
            standing: Standing::UpToDate,
            ..running(1_000, 1_000, 0)
        };
        assert_eq!(up_to_date.time_left(clock_at(600)), None);
    }

    #[test]
    fn the_percent_done_never_goes_past_all_of_it() {
        // expect: a third is 33 percent
        assert_eq!(running(1, 3, 0).percent_done(), 33);
        // and: more done than about counted is still all of it
        assert_eq!(running(1_200, 1_000, 0).percent_done(), 100);
        // and: a list counted empty is at none
        assert_eq!(running(0, 0, 0).percent_done(), 0);
    }

    #[test]
    fn only_lists_rebuilt_now_waiting_failed_or_stuck_need_a_look() {
        // given: a list that is up to date
        let up_to_date = Rebuild {
            standing: Standing::UpToDate,
            ..running(10, 10, 0)
        };

        // expect: it needs no look
        assert!(!up_to_date.needs_a_look());
        // and: one rebuilt now does
        assert!(running(1, 10, 0).needs_a_look());
        // and: one waiting does
        assert!(
            Rebuild {
                standing: Standing::Waiting {
                    owner: "projects".to_owned()
                },
                ..up_to_date.clone()
            }
            .needs_a_look()
        );
        // and: one whose last run failed somewhere does
        assert!(
            Rebuild {
                failures: 3,
                ..up_to_date.clone()
            }
            .needs_a_look()
        );
        // and: one stuck does
        assert!(
            Rebuild {
                stuck: true,
                ..up_to_date
            }
            .needs_a_look()
        );
    }

    #[test]
    fn the_lists_are_grouped_by_their_feature_in_the_order_the_features_come() {
        // given: lists of scenes, ideas and scenes again
        let scenes = running(1, 2, 0);
        let ideas = Rebuild {
            listener: "catalogue-idea".to_owned(),
            feature: "ideas".to_owned(),
            ..running(1, 2, 0)
        };
        let copy = Rebuild {
            listener: "scenes-remember-projects".to_owned(),
            ..running(1, 2, 0)
        };

        // when: they are grouped
        let grouped = by_feature(&[scenes.clone(), ideas.clone(), copy.clone()]);

        // then: scenes come first with both their lists, then ideas
        assert_eq!(
            grouped,
            vec![
                ("scenes".to_owned(), vec![scenes, copy]),
                ("ideas".to_owned(), vec![ideas]),
            ]
        );
    }
}
