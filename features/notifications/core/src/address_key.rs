use std::fmt::{self, Debug, Formatter};

use async_trait::async_trait;
use email::EmailAddress;
use email::{AddressDigest, AddressKey};

use crate::catalog::CatalogError;

const LINK: &[u8] = b"unsubscribe-link";
const DIGEST_BYTES: usize = 32;
const SEAL_BYTES: usize = 16;

/// Where the instance keeps its key for addresses.
/// The first time the key is asked for, one is drawn.
/// The instance asks for it as it starts, so asking later only reads it.
/// Personal data: none. The key itself says nothing about anyone.
/// Kept for as long as the instance exists, so digests and tokens stay the same.
/// Losing it would let every unsubscribed address get mail again.
/// Cleaned up: never, since it holds no personal data.
#[async_trait]
pub trait AddressKeys: Send + Sync {
    async fn key(&self) -> Result<AddressKey, CatalogError>;
}

/// The token in an unsubscribe link.
/// It holds the address's digest and a seal, so nobody without the key can make one.
#[derive(Clone, PartialEq, Eq)]
pub struct UnsubscribeToken(String);

impl UnsubscribeToken {
    /// The token for an address's unsubscribe link.
    pub fn for_address(address: &EmailAddress, key: &AddressKey) -> Self {
        let digest = AddressDigest::of(address, key);
        let seal = key.seal(LINK, &digest.bytes().unwrap_or_default());

        Self(format!(
            "{}{}",
            digest.as_str(),
            email::hex::written(&seal[..SEAL_BYTES])
        ))
    }

    pub fn presented(raw: &str) -> Self {
        Self(raw.trim().to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The digest of the address the token was made for.
    /// A token cut short, or not made with this key, gives none.
    pub fn digest(&self, key: &AddressKey) -> Option<AddressDigest> {
        let bytes = email::hex::read(&self.0)?;
        if bytes.len() != DIGEST_BYTES + SEAL_BYTES {
            return None;
        }
        let (digest, seal) = bytes.split_at(DIGEST_BYTES);
        if !key.sealed(LINK, digest, seal) {
            return None;
        }

        Some(AddressDigest::from_bytes(digest))
    }
}

impl Debug for UnsubscribeToken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("UnsubscribeToken(…)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ada() -> EmailAddress {
        EmailAddress::new("ada@example.com").expect("a valid address")
    }

    #[test]
    fn a_token_gives_the_digest_of_its_address() {
        // given: the instance's key
        let key = AddressKey::drawn();

        // when: a token is made for Ada's address
        let token = UnsubscribeToken::for_address(&ada(), &key);

        // then: it gives the digest of her address
        assert_eq!(token.digest(&key), Some(AddressDigest::of(&ada(), &key)));
    }

    #[test]
    fn a_token_cut_short_or_changed_gives_nothing() {
        // given: a token for Ada's address
        let key = AddressKey::drawn();
        let whole = UnsubscribeToken::for_address(&ada(), &key);
        let mut changed = whole.as_str().to_owned();
        let last = if changed.ends_with('0') { "1" } else { "0" };
        changed.replace_range(changed.len() - 1.., last);

        // expect: neither a shorter nor a changed one gives a digest
        for token in [
            &whole.as_str()[..whole.as_str().len() - 2],
            &changed,
            "",
            "zz",
        ] {
            assert_eq!(UnsubscribeToken::presented(token).digest(&key), None);
        }
    }

    #[test]
    fn a_token_made_with_another_key_gives_nothing() {
        // given: a token made with another key
        let token = UnsubscribeToken::for_address(&ada(), &AddressKey::drawn());

        // expect: the instance's key finds no digest in it
        assert_eq!(token.digest(&AddressKey::drawn()), None);
    }

    #[test]
    fn a_digest_alone_makes_no_token() {
        // given: Ada's digest, as the instance keeps it
        let key = AddressKey::drawn();
        let digest = AddressDigest::of(&ada(), &key);

        // expect: it does not work as a token
        assert_eq!(
            UnsubscribeToken::presented(digest.as_str()).digest(&key),
            None
        );
    }
}
