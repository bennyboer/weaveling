use std::sync::Arc;

use time::OffsetDateTime;

use crate::{Admission, Rule, Throttles, ThrottlesError};

const THE_INSTANCE: &str = "instance";

/// A number of tries the whole instance allows each hour, whoever makes them.
/// Each hour is counted afresh.
/// Several features share one cap by holding clones of it, so their tries are counted together.
/// The count is kept in the throttles the cap was made with.
#[derive(Clone)]
pub struct HourlyCap {
    guarded: &'static str,
    each_hour: u32,
    throttles: Arc<dyn Throttles>,
}

impl HourlyCap {
    pub fn new(guarded: &'static str, each_hour: u32, throttles: Arc<dyn Throttles>) -> Self {
        Self {
            guarded,
            each_hour,
            throttles,
        }
    }

    /// The same cap, but allowing the given number of tries each hour instead.
    pub fn allowing(self, each_hour: u32) -> Self {
        Self { each_hour, ..self }
    }

    /// Another cap kept in the same throttles, counted apart under its own name,
    /// allowing the given number of tries each hour.
    pub fn apart(&self, guarded: &'static str, each_hour: u32) -> Self {
        Self {
            guarded,
            each_hour,
            throttles: self.throttles.clone(),
        }
    }

    /// Counts one try in the current hour.
    /// Once the hour's tries are used up, it answers how long until the next hour begins.
    pub async fn admit(&self, at: OffsetDateTime) -> Result<Admission, ThrottlesError> {
        let (this_hour, left) = crate::hour_of(THE_INSTANCE, at);

        Ok(
            match self
                .throttles
                .admit(self.guarded, &this_hour, Rule::capped(self.each_hour), at)
                .await?
            {
                Admission::Admitted => Admission::Admitted,
                Admission::Wait(_) => Admission::Wait(left),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::InMemoryThrottles;

    #[tokio::test]
    async fn clones_of_a_cap_count_together_until_the_next_hour() {
        // given: a cap of two each hour, held twice, at twenty to the hour
        let at = clock::at(1_700_000_000);
        let one = HourlyCap::new("mailing", 2, Arc::new(InMemoryThrottles::default()));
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
    async fn a_cap_apart_is_counted_on_its_own() {
        // given: a cap of one each hour, and one apart from it of one too
        let at = clock::at(1_700_000_000);
        let one = HourlyCap::new("codes", 1, Arc::new(InMemoryThrottles::default()));
        let apart = one.apart("notices", 1);

        // when: the first cap's try is used up
        let first = one.admit(at).await.expect("admitting should succeed");

        // then: the cap apart still admits its own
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
