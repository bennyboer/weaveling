use time::Duration;

/// How many tries someone may make in each stretch of time, such as five projects each hour.
/// Each stretch is counted afresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimit {
    pub most: u32,
    pub per: Duration,
}

impl RateLimit {
    /// So many tries in each hour.
    pub const fn hourly(most: u32) -> Self {
        Self {
            most,
            per: Duration::HOUR,
        }
    }
}
