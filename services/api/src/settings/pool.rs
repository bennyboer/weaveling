use thiserror::Error;

use super::{Setting, Settings};

pub const WEAVELING_POOL_PER_FEATURE: &str = "WEAVELING_POOL_PER_FEATURE";

/// How many connections each feature holds to its PostgreSQL database, unless set.
pub const POOL_PER_FEATURE: u32 = 5;

#[derive(Debug, Error, PartialEq, Eq)]
#[error(
    "{setting}; set it to how many connections each feature holds to its database, a whole number above nought"
)]
pub struct UnreadablePool {
    pub setting: Setting,
}

impl Settings {
    /// How many connections each feature holds to its PostgreSQL database at most.
    pub fn pool_per_feature(&self) -> Result<u32, UnreadablePool> {
        let Some(setting) = &self.pool_per_feature else {
            return Ok(POOL_PER_FEATURE);
        };

        setting
            .value
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|most| *most > 0)
            .ok_or_else(|| UnreadablePool {
                setting: setting.clone(),
            })
    }
}
