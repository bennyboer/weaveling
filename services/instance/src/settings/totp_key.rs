use accounts_core::TotpKey;
use thiserror::Error;

use super::Settings;

pub const WEAVELING_TOTP_KEY: &str = "WEAVELING_TOTP_KEY";
pub const WEAVELING_TOTP_KEY_FILE: &str = "WEAVELING_TOTP_KEY_FILE";

#[derive(Debug, Error, PartialEq, Eq)]
#[error(
    "{0} is no TOTP key; set it to 64 hexadecimal digits, such as `openssl rand -hex 32` prints"
)]
pub struct UnreadableTotpKey(pub String);

impl Settings {
    pub fn totp_key(&self) -> Result<Option<TotpKey>, UnreadableTotpKey> {
        self.totp_key
            .as_ref()
            .map(|setting| {
                TotpKey::from_hex(&setting.value)
                    .map_err(|_| UnreadableTotpKey(setting.source.clone()))
            })
            .transpose()
    }
}
