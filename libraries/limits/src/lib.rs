mod forgetting;
mod kept;
mod memory;
mod rate_limit;
mod rate_limiter;
mod shared_rate_limit;
pub mod suite;
mod tries;

use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;

pub use forgetting::ForgetOldTries;
pub use kept::{LIMIT_REACHED, Limit, LimitReached};
pub use memory::InMemoryThrottles;
pub use rate_limit::RateLimit;
pub use rate_limiter::RateLimiter;
pub use shared_rate_limit::{Share, SharedRateLimit, Unshareable};
pub use tries::{Admission, Tries, TriesLimit, hour_of, stretch_of};

#[derive(Debug, Error)]
pub enum ThrottlesError {
    #[error("the throttles could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

/// Personal data: whom each count of tries is about.
/// A feature picks that key, such as an email address, an account id or an IP address.
/// A `RateLimiter` counts the whole instance, about nobody, unless it is asked about someone, such as the
/// mails to one address, the projects one account starts or what one IP address asks. Then the count is about them.
/// Kept so that someone who tries too often has to wait.
/// Cleaned up: `clear` forgets a count once the try succeeds.
/// `ForgetOldTries` forgets counts whose last try is older than `Tries::FORGOTTEN_AFTER`.
/// Its chores are `forget-old-account-tries`, `forget-old-guests-tries`, `forget-old-blocks-tries`,
/// `forget-old-invitation-tries`, `forget-old-project-tries`, `forget-old-readings-tries`,
/// `forget-old-asset-tries` and `forget-old-comments-tries`.
#[async_trait]
pub trait Throttles: Send + Sync {
    async fn tries(&self, guarded: &str, about: &str) -> Result<Option<Tries>, ThrottlesError>;

    async fn admit(
        &self,
        guarded: &str,
        about: &str,
        rule: TriesLimit,
        at: OffsetDateTime,
    ) -> Result<Admission, ThrottlesError>;

    /// Counts one try without asking whether it may be made. It is for guards that count only what failed,
    /// and ask with `tries` before trying, so whoever succeeds is never counted.
    async fn count_try(
        &self,
        guarded: &str,
        about: &str,
        at: OffsetDateTime,
    ) -> Result<(), ThrottlesError>;

    async fn clear(&self, guarded: &str, about: &str) -> Result<(), ThrottlesError>;

    /// Forgets at most `at_most` counts whose last try was before `before`, the oldest first.
    /// A count a day old is reset on the next try anyway.
    /// So this only removes the record of whom the count was about.
    async fn forget_tried_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ThrottlesError>;
}

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;
#[cfg(feature = "postgres")]
pub use postgres::PostgresThrottles;

#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;
#[cfg(feature = "sqlite")]
pub use sqlite::SqliteThrottles;
