use std::fmt::{self, Debug, Formatter};

use email::{AddressDigest, AddressKey, EmailAddress};
use time::{Duration, OffsetDateTime};

const LINK: &[u8] = b"blocks-address-link";
const DIGEST_BYTES: usize = 32;
const UNTIL_BYTES: usize = 8;
const SEAL_BYTES: usize = 16;

/// How long a link to what an address blocks leads there.
pub const ADDRESS_LINK_LASTS: Duration = Duration::days(1);

/// The token in a link to what an address blocks.
/// It holds the address's digest, until when it lasts, and a seal over both,
/// so nobody without the key can make one, and it is checked without being kept.
#[derive(Clone, PartialEq, Eq)]
pub struct AddressLinkToken(String);

impl AddressLinkToken {
    /// The token for a link to what an address blocks, lasting until the moment given.
    pub fn for_address(address: &EmailAddress, key: &AddressKey, until: OffsetDateTime) -> Self {
        let mut told = AddressDigest::of(address, key).bytes().unwrap_or_default();
        told.extend_from_slice(&until.unix_timestamp().to_be_bytes());
        let seal = key.seal(LINK, &told);
        told.extend_from_slice(&seal[..SEAL_BYTES]);

        Self(email::hex::written(&told))
    }

    pub fn presented(raw: &str) -> Self {
        Self(raw.trim().to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The digest of the address the token was made for, while it lasts.
    /// A token run out, cut short, changed, or not made with this key gives none.
    pub fn digest_at(&self, key: &AddressKey, now: OffsetDateTime) -> Option<AddressDigest> {
        let bytes = email::hex::read(&self.0)?;
        if bytes.len() != DIGEST_BYTES + UNTIL_BYTES + SEAL_BYTES {
            return None;
        }
        let (told, seal) = bytes.split_at(DIGEST_BYTES + UNTIL_BYTES);
        if !key.sealed(LINK, told, seal) {
            return None;
        }
        let (digest, until) = told.split_at(DIGEST_BYTES);
        let until = i64::from_be_bytes(until.try_into().ok()?);
        if now.unix_timestamp() >= until {
            return None;
        }

        Some(AddressDigest::from_bytes(digest))
    }
}

impl Debug for AddressLinkToken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("AddressLinkToken(…)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    fn lena() -> EmailAddress {
        EmailAddress::new("lena@example.org").expect("an address is fine")
    }

    fn a_token(key: &AddressKey) -> AddressLinkToken {
        AddressLinkToken::for_address(&lena(), key, NOW + ADDRESS_LINK_LASTS)
    }

    #[test]
    fn a_token_gives_the_digest_of_its_address_until_it_runs_out() {
        // given: a token for lena's address, lasting a day
        let key = AddressKey::drawn();
        let token = a_token(&key);

        // then: it gives her address's digest until the day is over
        assert_eq!(
            token.digest_at(&key, NOW + ADDRESS_LINK_LASTS - Duration::SECOND),
            Some(AddressDigest::of(&lena(), &key))
        );
        assert_eq!(token.digest_at(&key, NOW + ADDRESS_LINK_LASTS), None);
    }

    #[test]
    fn a_token_cut_short_changed_or_made_with_another_key_gives_nothing() {
        // given: a token for lena's address
        let key = AddressKey::drawn();
        let written = a_token(&key).as_str().to_owned();
        let changed_until = {
            let mut bytes = email::hex::read(&written).expect("a token is hex");
            bytes[DIGEST_BYTES + UNTIL_BYTES - 1] ^= 1;
            email::hex::written(&bytes)
        };

        // expect: cut short, lasting longer than it was made for, or checked with another key, it gives none
        for (token, checked_with) in [
            (written[..written.len() - 2].to_owned(), key.clone()),
            (changed_until, key.clone()),
            (written.clone(), AddressKey::drawn()),
        ] {
            assert_eq!(
                AddressLinkToken::presented(&token).digest_at(&checked_with, NOW),
                None
            );
        }
    }

    #[test]
    fn a_token_never_shows_itself_when_debugged() {
        // expect: its debug form hides it
        let token = a_token(&AddressKey::drawn());
        assert_eq!(format!("{token:?}"), "AddressLinkToken(…)");
    }
}
