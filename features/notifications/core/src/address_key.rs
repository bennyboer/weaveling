use std::fmt::{self, Debug, Formatter};

use async_trait::async_trait;
use email::EmailAddress;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::catalog::CatalogError;

const ADDRESS: &[u8] = b"address";
const LINK: &[u8] = b"unsubscribe-link";
const DIGEST_BYTES: usize = 32;
const SEAL_BYTES: usize = 16;

/// The instance's key for addresses.
/// It makes an address's digest, and seals the tokens made for the address.
#[derive(Clone, PartialEq, Eq)]
pub struct AddressKey([u8; AddressKey::BYTES]);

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

/// An address as the instance keeps it for unsubscribing.
/// It is a keyed digest, so the address itself is never kept.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AddressDigest(String);

/// The token in an unsubscribe link.
/// It holds the address's digest and a seal, so nobody without the key can make one.
#[derive(Clone, PartialEq, Eq)]
pub struct UnsubscribeToken(String);

impl AddressKey {
    pub const BYTES: usize = 32;

    pub fn drawn() -> Self {
        let mut drawn = [0_u8; Self::BYTES];
        getrandom::fill(&mut drawn).expect("the system draws random bytes");

        Self(drawn)
    }

    pub fn kept(bytes: &[u8]) -> Option<Self> {
        Some(Self(bytes.try_into().ok()?))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn mac(&self, purpose: &[u8], data: &[u8]) -> Hmac<Sha256> {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&self.0).expect("an HMAC takes a key of any length");
        mac.update(purpose);
        mac.update(data);

        mac
    }
}

impl Debug for AddressKey {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("AddressKey(…)")
    }
}

impl AddressDigest {
    /// The digest of an address under the key.
    pub fn of(address: &EmailAddress, key: &AddressKey) -> Self {
        Self(crate::address_key::hex(&crate::address_key::digest_bytes(
            address, key,
        )))
    }

    pub fn kept(digest: String) -> Self {
        Self(digest)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl UnsubscribeToken {
    /// The token for an address's unsubscribe link.
    pub fn for_address(address: &EmailAddress, key: &AddressKey) -> Self {
        let digest = crate::address_key::digest_bytes(address, key);
        let seal = key.mac(LINK, &digest).finalize().into_bytes();

        Self(format!(
            "{}{}",
            crate::address_key::hex(&digest),
            crate::address_key::hex(&seal[..SEAL_BYTES])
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
        let bytes = crate::address_key::unhex(&self.0)?;
        if bytes.len() != DIGEST_BYTES + SEAL_BYTES {
            return None;
        }
        let (digest, seal) = bytes.split_at(DIGEST_BYTES);
        key.mac(LINK, digest).verify_truncated_left(seal).ok()?;

        Some(AddressDigest(crate::address_key::hex(digest)))
    }
}

impl Debug for UnsubscribeToken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("UnsubscribeToken(…)")
    }
}

fn digest_bytes(address: &EmailAddress, key: &AddressKey) -> Vec<u8> {
    key.mac(ADDRESS, address.as_str().as_bytes())
        .finalize()
        .into_bytes()
        .to_vec()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return None;
    }

    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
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
    fn an_address_has_the_same_digest_however_it_is_written() {
        // given: the instance's key
        let key = AddressKey::drawn();
        let shouting = EmailAddress::new(" ADA@Example.com ").expect("a valid address");

        // expect: the same digest for both ways of writing it
        assert_eq!(
            AddressDigest::of(&shouting, &key),
            AddressDigest::of(&ada(), &key)
        );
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
