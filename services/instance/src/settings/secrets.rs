use email::AddressKey;
use thiserror::Error;
use wiring::Secrets;

use super::Settings;
use crate::Backend;

pub const WEAVELING_ADDRESS_KEY: &str = "WEAVELING_ADDRESS_KEY";
pub const WEAVELING_ADDRESS_KEY_FILE: &str = "WEAVELING_ADDRESS_KEY_FILE";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnsetSecrets {
    #[error(
        "{0} is no address key; set it to 64 hexadecimal digits, such as `openssl rand -hex 32` prints"
    )]
    UnreadableAddressKey(String),
    #[error(
        "no address key is set, and one drawn anew would be lost at the next start, letting every address that unsubscribed or blocked a project be reached again; set [secrets] address_key_file, or {WEAVELING_ADDRESS_KEY_FILE}, to a file holding 64 hexadecimal digits, such as `openssl rand -hex 32` prints"
    )]
    NoAddressKey,
}

impl Settings {
    /// The secrets the instance keeps, as they are set.
    /// Where the work is kept in memory, nothing outlives the run, so they are drawn anew for it when unset.
    pub fn secrets(&self, backend: &Backend) -> Result<Secrets, UnsetSecrets> {
        let address_key = match (&self.address_key, backend) {
            (Some(setting), _) => email::hex::read(&setting.value)
                .and_then(|bytes| AddressKey::kept(&bytes))
                .ok_or_else(|| UnsetSecrets::UnreadableAddressKey(setting.source.clone()))?,
            (None, Backend::InMemory) => AddressKey::drawn(),
            (None, Backend::Postgres { .. } | Backend::Sqlite { .. }) => {
                return Err(UnsetSecrets::NoAddressKey);
            }
        };

        Ok(Secrets { address_key })
    }
}
