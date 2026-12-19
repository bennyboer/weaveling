use std::error::Error;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use clock::Clock;
use messaging::RETRIABLE_FOR;
use time::OffsetDateTime;

use crate::Chore;

pub const TOMBSTONES_KEPT_FOR: time::Duration = RETRIABLE_FOR.saturating_add(time::Duration::DAY);

pub const TOMBSTONES_EACH_BATCH: u64 = 500;

/// Personal data: none.
/// It keeps nothing itself, and only forgets the tombstones a store keeps.
/// Kept: nothing.
/// Cleaned up: not needed.
/// `ForgetOldTombstones` calls it to forget tombstones older than `TOMBSTONES_KEPT_FOR`.
#[async_trait]
pub trait Tombstones: Send + Sync {
    async fn forget_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, Box<dyn Error + Send + Sync>>;
}

pub fn tombstones_by<F, Forgetting, E>(forget: F) -> Arc<dyn Tombstones>
where
    F: Fn(OffsetDateTime, u64) -> Forgetting + Send + Sync + 'static,
    Forgetting: Future<Output = Result<u64, E>> + Send,
    E: Into<Box<dyn Error + Send + Sync>>,
{
    Arc::new(TombstonesBy(forget))
}

struct TombstonesBy<F>(F);

#[async_trait]
impl<F, Forgetting, E> Tombstones for TombstonesBy<F>
where
    F: Fn(OffsetDateTime, u64) -> Forgetting + Send + Sync,
    Forgetting: Future<Output = Result<u64, E>> + Send,
    E: Into<Box<dyn Error + Send + Sync>>,
{
    async fn forget_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, Box<dyn Error + Send + Sync>> {
        (self.0)(before, at_most).await.map_err(Into::into)
    }
}

pub struct ForgetOldTombstones {
    named: &'static str,
    tombstones: Arc<dyn Tombstones>,
    clock: Arc<dyn Clock>,
}

impl ForgetOldTombstones {
    /// The chore that forgets the tombstones `keeper` laid long ago, by calling `forget` on it.
    pub fn of<K, F, Forgetting, E>(
        named: &'static str,
        keeper: K,
        forget: F,
        clock: Arc<dyn Clock>,
    ) -> Self
    where
        K: Clone + Send + Sync + 'static,
        F: Fn(K, OffsetDateTime, u64) -> Forgetting + Send + Sync + 'static,
        Forgetting: Future<Output = Result<u64, E>> + Send,
        E: Into<Box<dyn Error + Send + Sync>>,
    {
        Self::new(
            named,
            crate::tombstones::tombstones_by(move |before, at_most| {
                forget(keeper.clone(), before, at_most)
            }),
            clock,
        )
    }

    pub fn new(
        named: &'static str,
        tombstones: Arc<dyn Tombstones>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            named,
            tombstones,
            clock,
        }
    }
}

#[async_trait]
impl Chore for ForgetOldTombstones {
    fn named(&self) -> &'static str {
        self.named
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let before = self.clock.now() - TOMBSTONES_KEPT_FOR;
        let mut forgotten = 0;

        loop {
            let batch = self
                .tombstones
                .forget_laid_before(before, TOMBSTONES_EACH_BATCH)
                .await?;
            forgotten += batch;
            if batch < TOMBSTONES_EACH_BATCH {
                return Ok(forgotten);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::Mutex;

    use clock::FixedClock;
    use time::macros::datetime;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-10-25 12:00 UTC);

    #[derive(Default)]
    struct Graveyard {
        laid: Mutex<Vec<OffsetDateTime>>,
        asked: Mutex<Vec<u64>>,
    }

    impl Graveyard {
        fn laid_at(at: &[OffsetDateTime]) -> Arc<Self> {
            Arc::new(Self {
                laid: Mutex::new(at.to_vec()),
                asked: Mutex::default(),
            })
        }

        fn batches_asked(&self) -> Vec<u64> {
            self.asked.lock().expect("not poisoned").clone()
        }

        fn left(&self) -> Vec<OffsetDateTime> {
            self.laid.lock().expect("not poisoned").clone()
        }

        fn forget_laid_before(&self, before: OffsetDateTime, at_most: u64) -> u64 {
            self.asked.lock().expect("not poisoned").push(at_most);
            let mut laid = self.laid.lock().expect("not poisoned");
            let mut forgotten = 0;
            while forgotten < at_most {
                let Some(oldest) = laid.iter().position(|at| *at < before) else {
                    break;
                };
                laid.remove(oldest);
                forgotten += 1;
            }

            forgotten
        }
    }

    fn forgetting(graveyard: &Arc<Graveyard>) -> ForgetOldTombstones {
        let graveyard = graveyard.clone();
        ForgetOldTombstones::new(
            "forget-old-tombstones-of-somewhere",
            crate::tombstones_by(move |before, at_most| {
                let forgotten = graveyard.forget_laid_before(before, at_most);
                async move { Ok::<_, Infallible>(forgotten) }
            }),
            Arc::new(FixedClock::new(NOW)),
        )
    }

    #[tokio::test]
    async fn tombstones_are_forgotten_a_day_after_a_change_about_them_may_no_longer_be_retried() {
        // given: tombstones laid around a day past the retry window
        let kept = NOW - RETRIABLE_FOR - time::Duration::DAY;
        let graveyard = Graveyard::laid_at(&[
            kept - time::Duration::seconds(1),
            kept,
            NOW - RETRIABLE_FOR - time::Duration::seconds(1),
        ]);

        // when: old tombstones are forgotten
        let cleared = forgetting(&graveyard)
            .carry_out()
            .await
            .expect("forgetting should succeed");

        // then: only the one older than that is forgotten
        assert_eq!(cleared, 1);
        assert_eq!(
            graveyard.left(),
            vec![kept, NOW - RETRIABLE_FOR - time::Duration::seconds(1)],
            "a change about it may have happened a little after it was laid, and is retried as long \
             after that"
        );
    }

    #[tokio::test]
    async fn a_backlog_is_forgotten_batch_by_batch_until_one_comes_back_short() {
        // given: a backlog larger than two batches
        let long_gone = NOW - TOMBSTONES_KEPT_FOR - time::Duration::DAY;
        let backlog = usize::try_from(TOMBSTONES_EACH_BATCH * 2 + 1).expect("a small number");
        let mut laid = vec![long_gone; backlog];
        laid.push(NOW);
        let graveyard = Graveyard::laid_at(&laid);

        // when: old tombstones are forgotten
        let cleared = forgetting(&graveyard)
            .carry_out()
            .await
            .expect("forgetting should succeed");

        // then: the whole backlog is forgotten
        assert_eq!(cleared, TOMBSTONES_EACH_BATCH * 2 + 1);
        assert_eq!(graveyard.left(), vec![NOW]);
        // and: batch by batch until one came back short
        assert_eq!(
            graveyard.batches_asked(),
            vec![TOMBSTONES_EACH_BATCH; 3],
            "each batch is its own short work, and a short one says nothing is left"
        );
    }

    #[test]
    fn the_chore_goes_by_the_name_its_feature_gives_it_and_comes_round_hourly() {
        // given: the chore
        let chore = forgetting(&Arc::default());

        // then: it goes by its feature's name and comes round hourly
        assert_eq!(chore.named(), "forget-old-tombstones-of-somewhere");
        assert_eq!(chore.every(), Duration::from_secs(60 * 60));
    }
}
