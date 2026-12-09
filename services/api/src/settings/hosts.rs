use axum::http::uri::Authority;
use thiserror::Error;

use super::{Setting, Settings};

pub const WEAVELING_HOSTS: &str = "WEAVELING_HOSTS";

#[derive(Debug, Error, PartialEq, Eq)]
#[error(
    "{setting}, where '{host}' is no host name; name each alone, such as mybox.local, without a scheme or a port"
)]
pub struct UnreadableHosts {
    pub setting: Setting,
    pub host: String,
}

impl Settings {
    /// The names the instance is opened by, besides localhost, a plain IP address and its public URL.
    /// For example, a name on a home network.
    pub fn hosts(&self) -> Result<Vec<String>, UnreadableHosts> {
        let Some(setting) = &self.hosts else {
            return Ok(Vec::new());
        };

        setting
            .value
            .split(',')
            .map(str::trim)
            .filter(|host| !host.is_empty())
            .map(|host| {
                match host
                    .parse::<Authority>()
                    .ok()
                    .filter(|authority| authority.as_str() == authority.host())
                {
                    Some(_) => Ok(host.to_ascii_lowercase()),
                    None => Err(UnreadableHosts {
                        setting: setting.clone(),
                        host: host.to_owned(),
                    }),
                }
            })
            .collect()
    }
}
