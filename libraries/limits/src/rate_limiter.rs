use std::sync::Arc;

use time::{Duration, OffsetDateTime};

use crate::{Admission, RateLimit, Throttles, ThrottlesError, Tries, TriesLimit};

const THE_INSTANCE: &str = "instance";

/// Counts tries against a rate limit, across the whole instance or about someone.
/// Each stretch is counted afresh.
/// Several features share one limiter by holding clones of it, so their tries are counted together.
/// The count is kept in the throttles the limiter was made with.
#[derive(Clone)]
pub struct RateLimiter {
    guarded: &'static str,
    tries: u32,
    per: Duration,
    throttles: Arc<dyn Throttles>,
}

impl RateLimiter {
    /// A limiter of as many tries as the rate limit gives in each of its stretches.
    /// A stretch is a day at most, as tries are forgotten after a day.
    /// A longer stretch is taken as a day, and one shorter than a second as a second.
    pub fn new(guarded: &'static str, limit: RateLimit, throttles: Arc<dyn Throttles>) -> Self {
        Self {
            guarded,
            tries: limit.most,
            per: crate::rate_limiter::within_a_day(limit.per),
            throttles,
        }
    }

    /// The same limiter, but allowing as many tries as the given rate limit instead.
    pub fn allowing(self, limit: RateLimit) -> Self {
        Self {
            tries: limit.most,
            per: crate::rate_limiter::within_a_day(limit.per),
            ..self
        }
    }

    /// Another limiter kept in the same throttles, counted apart under its own name,
    /// allowing as many tries as the given rate limit.
    pub fn apart(&self, guarded: &'static str, limit: RateLimit) -> Self {
        Self::new(guarded, limit, self.throttles.clone())
    }

    /// Counts one try in the current stretch, across the whole instance.
    /// Once the stretch's tries are used up, it answers how long until the next one begins.
    pub async fn admit(&self, at: OffsetDateTime) -> Result<Admission, ThrottlesError> {
        self.admit_about(THE_INSTANCE, at).await
    }

    /// Counts one try about someone in the current stretch, apart from the tries about anyone else,
    /// such as the mails to one address.
    /// Once the stretch's tries about them are used up, it answers how long until the next one begins.
    pub async fn admit_about(
        &self,
        about: &str,
        at: OffsetDateTime,
    ) -> Result<Admission, ThrottlesError> {
        let (this_stretch, left) = crate::stretch_of(about, at, self.per);

        Ok(
            match self
                .throttles
                .admit(
                    self.guarded,
                    &this_stretch,
                    TriesLimit::capped(self.tries),
                    at,
                )
                .await?
            {
                Admission::Admitted => Admission::Admitted,
                Admission::Wait(_) => Admission::Wait(left),
            },
        )
    }

    /// Whether one more try about someone fits in the current stretch, without counting it.
    /// It is for what is counted only once it succeeded, with `count_about`, so that a try
    /// refused for another reason uses up nothing. Tries made at the same moment may each be
    /// admitted, so the limit may be passed by as many.
    pub async fn admission_about(
        &self,
        about: &str,
        at: OffsetDateTime,
    ) -> Result<Admission, ThrottlesError> {
        let (this_stretch, left) = crate::stretch_of(about, at, self.per);
        let tried = self
            .throttles
            .tries(self.guarded, &this_stretch)
            .await?
            .filter(|tries| !tries.is_forgotten(at))
            .map_or(0, |tries| tries.counted);

        Ok(if tried < self.tries {
            Admission::Admitted
        } else {
            Admission::Wait(left)
        })
    }

    /// Counts one try about someone in the current stretch, once it succeeded.
    pub async fn count_about(&self, about: &str, at: OffsetDateTime) -> Result<(), ThrottlesError> {
        let (this_stretch, _) = crate::stretch_of(about, at, self.per);

        self.throttles
            .count_try(self.guarded, &this_stretch, at)
            .await
    }
}

fn within_a_day(per: Duration) -> Duration {
    per.clamp(Duration::SECOND, Tries::FORGOTTEN_AFTER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InMemoryThrottles;

    #[tokio::test]
    async fn clones_of_a_cap_count_together_until_the_next_hour() {
        // given: a limiter of two each hour, held twice, at twenty to the hour
        let at = clock::at(1_700_000_000);
        let one = RateLimiter::new(
            "mailing",
            RateLimit::hourly(2),
            Arc::new(InMemoryThrottles::default()),
        );
        let other = one.clone();

        // when: each holder makes one try
        let first = one.admit(at).await.expect("admitting should succeed");
        let second = other.admit(at).await.expect("admitting should succeed");

        // then: both are admitted
        assert_eq!((first, second), (Admission::Admitted, Admission::Admitted));
        // and: a third waits until the next hour
        assert_eq!(
            one.admit(at).await.expect("admitting should succeed"),
            Admission::Wait(Duration::minutes(46) + Duration::seconds(40))
        );
        // and: in the next hour it is admitted
        assert_eq!(
            other
                .admit(at + Duration::minutes(47))
                .await
                .expect("admitting should succeed"),
            Admission::Admitted
        );
    }

    #[tokio::test]
    async fn a_try_asked_about_is_counted_only_once_it_is_counted() {
        // given: a limiter of two each hour
        let at = clock::at(1_700_000_000);
        let limiter = RateLimiter::new(
            "starting",
            RateLimit::hourly(2),
            Arc::new(InMemoryThrottles::default()),
        );

        // when: it is asked about ada three times without counting
        for _ in 0..3 {
            // then: each is admitted
            assert_eq!(
                limiter
                    .admission_about("ada", at)
                    .await
                    .expect("asking should succeed"),
                Admission::Admitted
            );
        }

        // when: two tries about ada are counted
        for _ in 0..2 {
            limiter
                .count_about("ada", at)
                .await
                .expect("counting should succeed");
        }

        // then: a third is told to wait until the next hour
        assert_eq!(
            limiter
                .admission_about("ada", at)
                .await
                .expect("asking should succeed"),
            Admission::Wait(Duration::minutes(46) + Duration::seconds(40))
        );
        // and: tries about someone else are still admitted
        assert_eq!(
            limiter
                .admission_about("grace", at)
                .await
                .expect("asking should succeed"),
            Admission::Admitted
        );
        // and: in the next hour ada is admitted again
        assert_eq!(
            limiter
                .admission_about("ada", at + Duration::minutes(47))
                .await
                .expect("asking should succeed"),
            Admission::Admitted
        );
    }

    #[tokio::test]
    async fn a_cap_over_more_than_a_day_is_counted_by_the_day() {
        // given: a limiter of one each week, at noon
        let noon = clock::at(1_700_000_000 - 1_700_000_000 % 86_400 + 43_200);
        let weekly = RateLimiter::new(
            "mailing",
            RateLimit {
                most: 1,
                per: Duration::weeks(1),
            },
            Arc::new(InMemoryThrottles::default()),
        );

        // when: its one try is used
        weekly.admit(noon).await.expect("admitting should succeed");

        // then: a second waits only until midnight
        assert_eq!(
            weekly.admit(noon).await.expect("admitting should succeed"),
            Admission::Wait(Duration::hours(12))
        );
    }

    #[tokio::test]
    async fn a_cap_over_a_day_is_counted_afresh_each_day() {
        // given: a limiter of one each day, at noon
        let noon = clock::at(1_700_000_000 - 1_700_000_000 % 86_400 + 43_200);
        let daily = RateLimiter::new(
            "mailing",
            RateLimit {
                most: 1,
                per: Duration::days(1),
            },
            Arc::new(InMemoryThrottles::default()),
        );

        // when: its one try is used
        let first = daily.admit(noon).await.expect("admitting should succeed");

        // then: a second waits until midnight
        assert_eq!(first, Admission::Admitted);
        assert_eq!(
            daily.admit(noon).await.expect("admitting should succeed"),
            Admission::Wait(Duration::hours(12))
        );
        // and: the next day it is admitted
        assert_eq!(
            daily
                .admit(noon + Duration::hours(12))
                .await
                .expect("admitting should succeed"),
            Admission::Admitted
        );
    }

    #[tokio::test]
    async fn tries_about_one_are_counted_apart_from_those_about_another() {
        // given: a limiter of one each hour
        let at = clock::at(1_700_000_000);
        let limiter = RateLimiter::new(
            "mailing-to",
            RateLimit::hourly(1),
            Arc::new(InMemoryThrottles::default()),
        );

        // when: lena's one try is used
        let lenas = limiter
            .admit_about("lena@example.org", at)
            .await
            .expect("admitting should succeed");

        // then: jonas still has his
        assert_eq!(lenas, Admission::Admitted);
        assert_eq!(
            limiter
                .admit_about("jonas@example.org", at)
                .await
                .expect("admitting should succeed"),
            Admission::Admitted
        );
        // and: lena waits
        assert!(matches!(
            limiter
                .admit_about("lena@example.org", at)
                .await
                .expect("admitting should succeed"),
            Admission::Wait(_)
        ));
    }

    #[tokio::test]
    async fn a_cap_apart_is_counted_on_its_own() {
        // given: a limiter of one each hour, and one apart from it of one too
        let at = clock::at(1_700_000_000);
        let one = RateLimiter::new(
            "codes",
            RateLimit::hourly(1),
            Arc::new(InMemoryThrottles::default()),
        );
        let apart = one.apart("notices", RateLimit::hourly(1));

        // when: the first limiter's try is used up
        let first = one.admit(at).await.expect("admitting should succeed");

        // then: the limiter apart still admits its own
        assert_eq!(first, Admission::Admitted);
        assert_eq!(
            apart.admit(at).await.expect("admitting should succeed"),
            Admission::Admitted
        );
        // and: each is used up on its own
        assert!(matches!(
            one.admit(at).await.expect("admitting should succeed"),
            Admission::Wait(_)
        ));
        assert!(matches!(
            apart.admit(at).await.expect("admitting should succeed"),
            Admission::Wait(_)
        ));
    }
}
