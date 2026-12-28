use std::error::Error;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chores::Chore;
use clock::Clock;
use time::OffsetDateTime;

/// How long the stream of an aggregate that ended is kept before it is forgotten whole.
pub const ENDED_KEPT_FOR: time::Duration = time::Duration::days(90);

/// How many ended streams the chore forgets in one round, each in a short transaction of its own.
pub const ENDED_EACH_BATCH: u64 = 100;

#[async_trait]
trait ForgetsEnded: Send + Sync {
    async fn forget_ended_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, Box<dyn Error + Send + Sync>>;
}

struct ForgettingBy<F>(F);

#[async_trait]
impl<F, Forgetting, E> ForgetsEnded for ForgettingBy<F>
where
    F: Fn(OffsetDateTime, u64) -> Forgetting + Send + Sync,
    Forgetting: Future<Output = Result<u64, E>> + Send,
    E: Into<Box<dyn Error + Send + Sync>>,
{
    async fn forget_ended_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, Box<dyn Error + Send + Sync>> {
        (self.0)(before, at_most).await.map_err(Into::into)
    }
}

/// The chore that forgets whole the streams of aggregates that ended longer ago than `ENDED_KEPT_FOR`, hourly.
/// Personal data: none. It keeps nothing itself.
pub struct ForgetEndedStreams {
    named: &'static str,
    forgetting: Arc<dyn ForgetsEnded>,
    clock: Arc<dyn Clock>,
}

impl ForgetEndedStreams {
    /// The chore that forgets what ended long ago in `keeper`, by calling `forget` on it.
    /// `forget` forgets at most the number it is given, those that ended first coming first,
    /// and answers how many it looked at.
    pub fn of<K, F, Forgetting, E>(
        named: &'static str,
        keeper: K,
        forget: F,
        clock: Arc<dyn Clock>,
    ) -> Self
    where
        K: Clone + Send + Sync + 'static,
        F: Fn(K, OffsetDateTime, u64) -> Forgetting + Send + Sync + 'static,
        Forgetting: Future<Output = Result<u64, E>> + Send + 'static,
        E: Into<Box<dyn Error + Send + Sync>> + 'static,
    {
        Self {
            named,
            forgetting: Arc::new(ForgettingBy(move |before, at_most| {
                forget(keeper.clone(), before, at_most)
            })),
            clock,
        }
    }
}

#[async_trait]
impl Chore for ForgetEndedStreams {
    fn named(&self) -> &'static str {
        self.named
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let before = self.clock.now() - ENDED_KEPT_FOR;
        let mut forgotten = 0;

        loop {
            let batch = self
                .forgetting
                .forget_ended_before(before, ENDED_EACH_BATCH)
                .await?;
            forgotten += batch;
            if batch < ENDED_EACH_BATCH {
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

    use super::*;

    fn now() -> OffsetDateTime {
        clock::at(1_793_000_000)
    }

    #[derive(Default)]
    struct Ended {
        at: Mutex<Vec<OffsetDateTime>>,
        asked: Mutex<Vec<u64>>,
    }

    impl Ended {
        fn at(at: &[OffsetDateTime]) -> Arc<Self> {
            Arc::new(Self {
                at: Mutex::new(at.to_vec()),
                asked: Mutex::default(),
            })
        }

        fn batches_asked(&self) -> Vec<u64> {
            self.asked.lock().expect("not poisoned").clone()
        }

        fn left(&self) -> Vec<OffsetDateTime> {
            self.at.lock().expect("not poisoned").clone()
        }

        fn forget_ended_before(&self, before: OffsetDateTime, at_most: u64) -> u64 {
            self.asked.lock().expect("not poisoned").push(at_most);
            let mut at = self.at.lock().expect("not poisoned");
            let mut forgotten = 0;
            while forgotten < at_most {
                let Some(oldest) = at.iter().position(|ended| *ended < before) else {
                    break;
                };
                at.remove(oldest);
                forgotten += 1;
            }

            forgotten
        }
    }

    fn forgetting(ended: &Arc<Ended>) -> ForgetEndedStreams {
        ForgetEndedStreams::of(
            "forget-ended-somethings",
            ended.clone(),
            |ended: Arc<Ended>, before, at_most| async move {
                Ok::<_, Infallible>(ended.forget_ended_before(before, at_most))
            },
            Arc::new(FixedClock::new(now())),
        )
    }

    #[tokio::test]
    async fn a_stream_is_forgotten_once_it_ended_ninety_days_ago() {
        // given: streams that ended around ninety days ago
        let kept = now() - time::Duration::days(90);
        let ended = Ended::at(&[kept - time::Duration::seconds(1), kept, now()]);

        // when: what ended long ago is forgotten
        let forgotten = forgetting(&ended)
            .carry_out()
            .await
            .expect("forgetting should succeed");

        // then: only the one that ended more than ninety days ago is forgotten
        assert_eq!(forgotten, 1);
        assert_eq!(ended.left(), vec![kept, now()]);
    }

    #[tokio::test]
    async fn a_backlog_is_forgotten_batch_by_batch_until_one_comes_back_short() {
        // given: a backlog larger than two batches
        let long_ago = now() - ENDED_KEPT_FOR - time::Duration::DAY;
        let backlog = usize::try_from(ENDED_EACH_BATCH * 2 + 1).expect("a small number");
        let mut at = vec![long_ago; backlog];
        at.push(now());
        let ended = Ended::at(&at);

        // when: what ended long ago is forgotten
        let forgotten = forgetting(&ended)
            .carry_out()
            .await
            .expect("forgetting should succeed");

        // then: the whole backlog is forgotten
        assert_eq!(forgotten, ENDED_EACH_BATCH * 2 + 1);
        assert_eq!(ended.left(), vec![now()]);
        // and: batch by batch until one came back short
        assert_eq!(ended.batches_asked(), vec![ENDED_EACH_BATCH; 3]);
    }

    #[test]
    fn the_chore_goes_by_the_name_its_feature_gives_it_and_comes_round_hourly() {
        // given: the chore
        let chore = forgetting(&Arc::default());

        // then: it goes by its feature's name and comes round hourly
        assert_eq!(chore.named(), "forget-ended-somethings");
        assert_eq!(chore.every(), Duration::from_secs(60 * 60));
    }
}
