use std::fmt::{self, Debug, Formatter};

use email::EmailAddress;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

const ADDRESS: &[u8] = b"address";

/// The instance's key for addresses.
/// It makes an address's digest, so every feature names an address alike without keeping it,
/// and seals what is made for an address, so nobody without the key can make it.
#[derive(Clone, PartialEq, Eq)]
pub struct AddressKey([u8; AddressKey::BYTES]);

/// An address as the instance keeps it where it must not keep the address itself.
/// It is a keyed digest: the same address, however it is written, has the same digest under one key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AddressDigest(String);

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

    /// The seal of what is given, for the purpose named.
    pub fn seal(&self, purpose: &[u8], data: &[u8]) -> Vec<u8> {
        self.mac(purpose, data).finalize().into_bytes().to_vec()
    }

    /// Whether the seal given is the start of the seal of what is given, for the purpose named.
    pub fn sealed(&self, purpose: &[u8], data: &[u8], seal: &[u8]) -> bool {
        self.mac(purpose, data).verify_truncated_left(seal).is_ok()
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
        Self(crate::hex(&key.seal(ADDRESS, address.as_str().as_bytes())))
    }

    /// A digest as it was written, read back.
    pub fn kept(digest: String) -> Self {
        Self(digest)
    }

    /// A digest from its bytes.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(crate::hex(bytes))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Its bytes; none for a digest kept that is no hex at all.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        crate::unhex(&self.0)
    }
}

/// Bytes written as lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Hex read back as bytes; none for text that is no hex.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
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
    fn an_address_has_another_digest_under_another_key() {
        // expect: two keys give two digests of one address
        assert_ne!(
            AddressDigest::of(&ada(), &AddressKey::drawn()),
            AddressDigest::of(&ada(), &AddressKey::drawn())
        );
    }

    #[test]
    fn a_digest_is_read_back_from_its_bytes() {
        // given: a digest
        let digest = AddressDigest::of(&ada(), &AddressKey::drawn());

        // expect: its bytes make it again
        assert_eq!(
            AddressDigest::from_bytes(&digest.bytes().expect("a digest is hex")),
            digest
        );
    }

    #[test]
    fn a_seal_holds_only_for_what_it_sealed_under_its_key() {
        // given: a seal of some data
        let key = AddressKey::drawn();
        let seal = key.seal(b"purpose", b"data");

        // expect: it holds whole and cut short, but not for other data, another purpose or another key
        assert!(key.sealed(b"purpose", b"data", &seal));
        assert!(key.sealed(b"purpose", b"data", &seal[..16]));
        assert!(!key.sealed(b"purpose", b"other", &seal));
        assert!(!key.sealed(b"other", b"data", &seal));
        assert!(!AddressKey::drawn().sealed(b"purpose", b"data", &seal));
    }

    #[test]
    fn hex_is_read_back_and_what_is_no_hex_is_not() {
        // expect: bytes come back, while odd lengths and other letters do not
        assert_eq!(unhex(&hex(&[0, 15, 255])), Some(vec![0, 15, 255]));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }
}
