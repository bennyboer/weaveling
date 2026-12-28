use std::net::SocketAddr;

use thiserror::Error;

use super::{Setting, Settings};

pub const WEAVELING_METRICS_LISTEN: &str = "WEAVELING_METRICS_LISTEN";

#[derive(Debug, Error, PartialEq, Eq)]
#[error(
    "{setting}; set it to an address and a port, such as 0.0.0.0:9300, or leave it out to serve no metrics"
)]
pub struct UnlistenableMetrics {
    pub setting: Setting,
}

impl Settings {
    /// Where Prometheus asks this instance for its metrics.
    /// Without the setting, no metrics are served, and none are counted either.
    pub fn metrics_listen(&self) -> Result<Option<SocketAddr>, UnlistenableMetrics> {
        let Some(setting) = &self.metrics_listen else {
            return Ok(None);
        };

        setting
            .value
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| UnlistenableMetrics {
                setting: setting.clone(),
            })
    }
}
