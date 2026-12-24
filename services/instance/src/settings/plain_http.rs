use thiserror::Error;

use super::{Setting, Settings};

pub const WEAVELING_SIGN_IN_OVER_PLAIN_HTTP: &str = "WEAVELING_SIGN_IN_OVER_PLAIN_HTTP";

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; set it to on or off")]
pub struct UnreadableSignInOverPlainHttp {
    pub setting: Setting,
}

impl Settings {
    /// Whether people may sign in over plain http, at an address on a home network, say.
    /// Browsers keep a session cookie marked `Secure` only over https or at localhost.
    /// So when this is on, the session cookies are handed out without that mark.
    pub fn sign_in_over_plain_http(&self) -> Result<bool, UnreadableSignInOverPlainHttp> {
        let Some(setting) = &self.sign_in_over_plain_http else {
            return Ok(false);
        };

        match setting.value.trim().to_lowercase().as_str() {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(UnreadableSignInOverPlainHttp {
                setting: setting.clone(),
            }),
        }
    }
}
