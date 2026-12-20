use messaging::CONSUMERS_FOR_EACH_LISTENER;
use thiserror::Error;

use super::{Setting, Settings};

pub const WEAVELING_CONSUMERS_FOR_EACH_LISTENER: &str = "WEAVELING_CONSUMERS_FOR_EACH_LISTENER";

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; set it to a whole number of at least 1, such as {CONSUMERS_FOR_EACH_LISTENER}")]
pub struct UnreadableConsumers {
    pub setting: Setting,
}

impl Settings {
    /// How many consumers take each listener's messages at once.
    /// With more than one, a listener may handle its messages out of the order they came in.
    pub fn consumers_for_each_listener(&self) -> Result<usize, UnreadableConsumers> {
        let Some(setting) = &self.consumers_for_each_listener else {
            return Ok(CONSUMERS_FOR_EACH_LISTENER);
        };

        setting
            .value
            .trim()
            .parse()
            .ok()
            .filter(|consumers| *consumers >= 1)
            .ok_or_else(|| UnreadableConsumers {
                setting: setting.clone(),
            })
    }
}
