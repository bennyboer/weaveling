use async_trait::async_trait;
use notifications_core::{AddressKey, AddressKeys, CatalogError};

/// The key for addresses, drawn for this process alone.
/// Personal data: none.
/// Kept only while the process runs.
#[derive(Debug)]
pub struct InMemoryAddressKeys {
    key: AddressKey,
}

impl InMemoryAddressKeys {
    pub fn new() -> Self {
        Self {
            key: AddressKey::drawn(),
        }
    }
}

impl Default for InMemoryAddressKeys {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl AddressKeys for InMemoryAddressKeys {
    async fn key(&self) -> Result<AddressKey, CatalogError> {
        Ok(self.key.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_process_keeps_one_key_and_another_draws_its_own() {
        // given: the keys of a process
        let keys = InMemoryAddressKeys::new();

        // then: it keeps one key
        assert_eq!(
            keys.key().await.expect("a key is at hand"),
            keys.key().await.expect("a key is at hand")
        );
        // and: another process draws its own
        assert_ne!(
            keys.key().await.expect("a key is at hand"),
            InMemoryAddressKeys::new()
                .key()
                .await
                .expect("a key is at hand")
        );
    }
}
