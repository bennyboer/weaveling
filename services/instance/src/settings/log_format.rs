use thiserror::Error;

use super::{Setting, Settings};

pub const WEAVELING_LOG_FORMAT: &str = "WEAVELING_LOG_FORMAT";

/// How the instance writes its logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// One line of plain text for each event, for people reading along.
    Text,
    /// One JSON object for each event, with each field of its own, for a collector such as Loki.
    Json,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; set it to 'text' or 'json'")]
pub struct UnreadableLogFormat {
    pub setting: Setting,
}

impl Settings {
    /// How the logs are written: as plain text unless told otherwise.
    pub fn log_format(&self) -> Result<LogFormat, UnreadableLogFormat> {
        let Some(setting) = &self.log_format else {
            return Ok(LogFormat::Text);
        };

        match setting.value.trim().to_ascii_lowercase().as_str() {
            "text" => Ok(LogFormat::Text),
            "json" => Ok(LogFormat::Json),
            _ => Err(UnreadableLogFormat {
                setting: setting.clone(),
            }),
        }
    }
}
