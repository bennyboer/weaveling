use invitations_core::TokenKey;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::InMemoryTokenKeys;

#[derive(Serialize, Deserialize)]
struct Written {
    key: Vec<u8>,
}

/// The key every invitation link is derived from, so links mailed before a reload still lead on.
impl Snapshotted for InMemoryTokenKeys {
    fn held(&self) -> Value {
        snapshots::written(&Written {
            key: self.read().as_bytes().to_vec(),
        })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let key = TokenKey::kept(&written.key).ok_or_else(|| Unreadable {
            why: format!(
                "a token key is {} bytes, not {}",
                TokenKey::BYTES,
                written.key.len()
            ),
        })?;
        *self.write() = key;

        Ok(())
    }
}
