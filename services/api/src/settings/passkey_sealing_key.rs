use accounts_core::SealingKey;
use thiserror::Error;

use super::Settings;

pub const WEAVELING_PASSKEY_SEALING_KEY: &str = "WEAVELING_PASSKEY_SEALING_KEY";
pub const WEAVELING_PASSKEY_SEALING_KEY_FILE: &str = "WEAVELING_PASSKEY_SEALING_KEY_FILE";

#[derive(Debug, Error, PartialEq, Eq)]
#[error(
    "{0} is no passkey sealing key; set it to 64 hexadecimal digits, such as `openssl rand -hex 32` prints"
)]
pub struct UnreadablePasskeySealingKey(pub String);

impl Settings {
    /// The key every instance seals its sign-ins by passkey with, if one is set.
    pub fn passkey_sealing_key(&self) -> Result<Option<SealingKey>, UnreadablePasskeySealingKey> {
        self.passkey_sealing_key
            .as_ref()
            .map(|setting| {
                SealingKey::from_hex(&setting.value)
                    .map_err(|_| UnreadablePasskeySealingKey(setting.source.clone()))
            })
            .transpose()
    }
}
