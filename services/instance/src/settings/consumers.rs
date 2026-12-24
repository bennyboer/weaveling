use messaging::{CONSUMERS_FOR_EACH_LISTENER, HANDLED_AT_ONCE, LISTENERS_SHARE_OF_POOL};
use thiserror::Error;

use super::{Setting, Settings};

pub const WEAVELING_CONSUMERS_FOR_EACH_LISTENER: &str = "WEAVELING_CONSUMERS_FOR_EACH_LISTENER";
pub const WEAVELING_MESSAGES_HANDLED_AT_ONCE: &str = "WEAVELING_MESSAGES_HANDLED_AT_ONCE";
pub const WEAVELING_LISTENERS_SHARE_OF_POOL: &str = "WEAVELING_LISTENERS_SHARE_OF_POOL";

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; set it to a whole number of at least 1, such as {usual}")]
pub struct UnreadableConsumers {
    pub setting: Setting,
    pub usual: usize,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; set it to a whole percentage from 1 to 100, such as {usual}")]
pub struct UnreadableShare {
    pub setting: Setting,
    pub usual: u8,
}

impl Settings {
    /// How many consumers take each listener's messages at once.
    /// With more than one, a listener may handle its messages out of the order they came in.
    pub fn consumers_for_each_listener(&self) -> Result<usize, UnreadableConsumers> {
        at_least_one(
            self.consumers_for_each_listener.as_ref(),
            CONSUMERS_FOR_EACH_LISTENER,
        )
    }

    /// How many messages all listeners together handle at once.
    pub fn messages_handled_at_once(&self) -> Result<usize, UnreadableConsumers> {
        at_least_one(self.messages_handled_at_once.as_ref(), HANDLED_AT_ONCE)
    }

    /// The percentage of each feature's pool its listeners may use.
    /// The rest stays free for requests and whatever else reads or writes.
    pub fn listeners_share_of_pool(&self) -> Result<u8, UnreadableShare> {
        let Some(setting) = self.listeners_share_of_pool.as_ref() else {
            return Ok(LISTENERS_SHARE_OF_POOL);
        };

        setting
            .value
            .trim()
            .parse()
            .ok()
            .filter(|percent| (1..=100).contains(percent))
            .ok_or_else(|| UnreadableShare {
                setting: setting.clone(),
                usual: LISTENERS_SHARE_OF_POOL,
            })
    }
}

fn at_least_one(setting: Option<&Setting>, usual: usize) -> Result<usize, UnreadableConsumers> {
    let Some(setting) = setting else {
        return Ok(usual);
    };

    setting
        .value
        .trim()
        .parse()
        .ok()
        .filter(|count| *count >= 1)
        .ok_or_else(|| UnreadableConsumers {
            setting: setting.clone(),
            usual,
        })
}
