mod leases;
mod memory;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use clock::Clock;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
use time::OffsetDateTime;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub use leases::{ChoreLeases, ChoreLeasesError, Lease};
pub use memory::InMemoryChoreLeases;

#[cfg(feature = "postgres")]
pub use postgres::PostgresChoreLeases;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteChoreLeases;

#[async_trait]
pub trait Chore: Send + Sync {
    fn named(&self) -> &'static str;

    fn every(&self) -> Duration;

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>>;
}

/// The chores whose work is kept in one database, with the leases kept beside it.
pub struct LeasedChores {
    pub leases: Arc<dyn ChoreLeases>,
    pub chores: Vec<Arc<dyn Chore>>,
}

pub struct Chores {
    stopping: watch::Sender<bool>,
    running: Vec<JoinHandle<()>>,
}

impl Chores {
    /// Runs each chore in a loop of its own until stopped.
    /// Before each run the chore takes the lease named after it for as long as its `every`,
    /// so of all instances only one does it each time round.
    pub fn started(leased: Vec<LeasedChores>, clock: Arc<dyn Clock>) -> Self {
        let (stopping, stopped) = watch::channel(false);
        let running: Vec<JoinHandle<()>> = leased
            .into_iter()
            .flat_map(|LeasedChores { leases, chores }| {
                chores.into_iter().map(move |chore| (chore, leases.clone()))
            })
            .map(|(chore, leases)| {
                tokio::spawn(coming_round(chore, leases, clock.clone(), stopped.clone()))
            })
            .collect();
        tracing::info!(chores = running.len(), "started the chores");

        Self { stopping, running }
    }

    pub async fn stop(self) {
        let _ = self.stopping.send(true);
        for chore in self.running {
            let _ = chore.await;
        }
    }
}

async fn coming_round(
    chore: Arc<dyn Chore>,
    leases: Arc<dyn ChoreLeases>,
    clock: Arc<dyn Clock>,
    mut stopped: watch::Receiver<bool>,
) {
    loop {
        let now = clock.now();
        let next_round = match leases.take(chore.named(), now, now + chore.every()).await {
            Ok(Lease::Taken) => {
                carried_out(chore.as_ref()).await;
                chore.every()
            }
            Ok(Lease::HeldUntil(until)) => Duration::try_from(until - now)
                .unwrap_or(Duration::ZERO)
                .min(chore.every()),
            Err(why) => {
                tracing::warn!(
                    chore = chore.named(),
                    %why,
                    "the lease of a chore could not be taken; it is done again later"
                );
                chore.every()
            }
        };
        tokio::select! {
            _ = tokio::time::sleep(next_round) => {}
            _ = stopped.changed() => break,
        }
    }
}

async fn carried_out(chore: &dyn Chore) {
    match chore.carry_out().await {
        Ok(0) => {}
        Ok(cleared) => tracing::info!(chore = chore.named(), cleared, "a chore was done"),
        Err(why) => tracing::warn!(
            chore = chore.named(),
            %why,
            "a chore failed; it is done again later"
        ),
    }
}

/// Until when a lease that could not be taken is held.
/// One handed back in between is free again at once.
#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn held_until(held_until: Option<i64>, now: OffsetDateTime) -> Result<Lease, ChoreLeasesError> {
    let Some(micros) = held_until else {
        return Ok(Lease::HeldUntil(now));
    };

    clock::from_microseconds(micros)
        .map(Lease::HeldUntil)
        .ok_or_else(|| ChoreLeasesError::Backend("a moment out of every range was kept".into()))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use clock::SystemClock;
    use time::OffsetDateTime;

    use super::*;

    struct Counted {
        named: &'static str,
        done: AtomicU64,
        failing: bool,
        every: Duration,
    }

    impl Counted {
        fn every(named: &'static str, every: Duration) -> Arc<Self> {
            Arc::new(Self {
                named,
                done: AtomicU64::new(0),
                failing: false,
                every,
            })
        }

        fn failing_every(named: &'static str, every: Duration) -> Arc<Self> {
            Arc::new(Self {
                named,
                done: AtomicU64::new(0),
                failing: true,
                every,
            })
        }

        fn times(&self) -> u64 {
            self.done.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl Chore for Counted {
        fn named(&self) -> &'static str {
            self.named
        }

        fn every(&self) -> Duration {
            self.every
        }

        async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
            self.done.fetch_add(1, Ordering::SeqCst);
            if self.failing {
                return Err("the store went away".into());
            }

            Ok(1)
        }
    }

    struct Unreachable;

    #[async_trait]
    impl ChoreLeases for Unreachable {
        async fn take(
            &self,
            _lease: &str,
            _now: OffsetDateTime,
            _until: OffsetDateTime,
        ) -> Result<Lease, ChoreLeasesError> {
            Err(ChoreLeasesError::Backend("the database went away".into()))
        }

        async fn hand_back(&self, _lease: &str) -> Result<bool, ChoreLeasesError> {
            Err(ChoreLeasesError::Backend("the database went away".into()))
        }
    }

    const BRISKLY: Duration = Duration::from_millis(10);
    const HOURLY: Duration = Duration::from_secs(3_600);

    fn started(leases: Arc<dyn ChoreLeases>, chores: Vec<Arc<Counted>>) -> Chores {
        Chores::started(
            vec![LeasedChores {
                leases,
                chores: chores
                    .into_iter()
                    .map(|chore| chore as Arc<dyn Chore>)
                    .collect(),
            }],
            Arc::new(SystemClock),
        )
    }

    fn alone(chores: Vec<Arc<Counted>>) -> Chores {
        started(Arc::new(InMemoryChoreLeases::new()), chores)
    }

    async fn until(reached: impl Fn() -> bool) {
        for _ in 0..500 {
            if reached() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    #[tokio::test]
    async fn a_chore_is_done_at_once_and_again_each_time_round() {
        // given: a brisk chore
        let chore = Counted::every("brisk", BRISKLY);

        // when: the chores run a while and stop
        let chores = alone(vec![chore.clone()]);
        until(|| chore.times() >= 3).await;
        chores.stop().await;

        // then: it was done again and again
        assert!(chore.times() >= 3, "done {} times", chore.times());
    }

    #[tokio::test]
    async fn each_chore_comes_round_as_often_as_it_says() {
        // given: a brisk chore
        let brisk = Counted::every("brisk", BRISKLY);
        // and: an hourly one
        let slow = Counted::every("slow", HOURLY);

        // when: the chores run a while and stop
        let chores = alone(vec![slow.clone(), brisk.clone()]);
        until(|| brisk.times() >= 3).await;
        chores.stop().await;

        // then: the brisk one was done again and again
        assert!(brisk.times() >= 3);
        // and: the hourly one once
        assert_eq!(slow.times(), 1, "an hour has not passed");
    }

    #[tokio::test]
    async fn a_chore_failing_keeps_neither_itself_nor_the_others_from_being_done_again() {
        // given: a failing chore
        let failing = Counted::failing_every("failing", BRISKLY);
        // and: another one
        let other = Counted::every("other", BRISKLY);

        // when: the chores run a while and stop
        let chores = alone(vec![failing.clone(), other.clone()]);
        until(|| failing.times() >= 2 && other.times() >= 2).await;
        chores.stop().await;

        // then: both were done again
        assert!(failing.times() >= 2);
        assert!(other.times() >= 2);
    }

    #[tokio::test]
    async fn stopped_chores_are_done_no_more() {
        // given: running chores
        let chore = Counted::every("brisk", BRISKLY);
        let chores = alone(vec![chore.clone()]);
        until(|| chore.times() >= 1).await;

        // when: they are stopped
        chores.stop().await;
        let then = chore.times();
        tokio::time::sleep(Duration::from_millis(50)).await;

        // then: the chore is done no more
        assert_eq!(chore.times(), then);
    }

    #[tokio::test]
    async fn stopping_does_not_wait_for_a_slow_chore_to_come_round() {
        // given: running chores with an hourly one
        let slow = Counted::every("slow", HOURLY);
        let chores = alone(vec![slow.clone()]);
        until(|| slow.times() >= 1).await;

        // then: stopping them ends at once
        tokio::time::timeout(Duration::from_secs(5), chores.stop())
            .await
            .expect("stopping ends the wait at once");
    }

    #[tokio::test]
    async fn of_two_instances_sharing_the_leases_only_one_does_a_chore_each_time_round() {
        // given: the leases of one database
        let leases: Arc<dyn ChoreLeases> = Arc::new(InMemoryChoreLeases::new());
        // and: the same hourly chore on two instances
        let here = Counted::every("slow", HOURLY);
        let there = Counted::every("slow", HOURLY);

        // when: both instances run their chores a while
        let first = started(leases.clone(), vec![here.clone()]);
        let second = started(leases, vec![there.clone()]);
        until(|| here.times() + there.times() >= 1).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        first.stop().await;
        second.stop().await;

        // then: the chore was done once in all
        assert_eq!(here.times() + there.times(), 1);
    }

    #[tokio::test]
    async fn a_chore_whose_lease_is_held_is_done_once_the_lease_runs_out_not_a_whole_round_later() {
        // given: the lease of an hourly chore, held a little longer by an instance gone
        let leases = InMemoryChoreLeases::new();
        let now = SystemClock.now();
        leases
            .take("slow", now, now + Duration::from_millis(150))
            .await
            .expect("taking should succeed");
        let chore = Counted::every("slow", HOURLY);

        // when: the chores start
        let chores = started(Arc::new(leases), vec![chore.clone()]);
        tokio::time::sleep(Duration::from_millis(50)).await;

        // then: the chore is not done while the lease is held
        assert_eq!(chore.times(), 0);

        // when: the lease runs out
        until(|| chore.times() >= 1).await;
        chores.stop().await;

        // then: the chore is done, though an hour has not passed
        assert_eq!(chore.times(), 1);
    }

    #[tokio::test]
    async fn a_chore_whose_lease_cannot_be_taken_is_not_done() {
        // given: a brisk chore whose leases cannot be reached
        let chore = Counted::every("brisk", BRISKLY);

        // when: the chores run a while
        let chores = started(Arc::new(Unreachable), vec![chore.clone()]);
        tokio::time::sleep(Duration::from_millis(50)).await;
        chores.stop().await;

        // then: the chore was never done
        assert_eq!(chore.times(), 0);
    }
}
