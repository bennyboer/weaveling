use std::fmt::{self, Debug, Formatter};
use std::sync::Arc;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, Generate, KeyInit, Nonce, Payload};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use time::{Duration, OffsetDateTime};
use webauthn_rs::prelude::{
    Credential, CredentialID, DiscoverableAuthentication, Passkey, PasskeyRegistration,
    PublicKeyCredential, RegisterPublicKeyCredential, SecurityKey, SecurityKeyAuthentication,
    SecurityKeyRegistration, Url,
};
use webauthn_rs::{Webauthn, WebauthnBuilder};

use crate::id::AccountId;
use crate::key::{KeyId, KeyRole};
use crate::secrets::KeyCredential;
use crate::session::{TokenDigest, hex};

/// Adds keys and passkeys, and signs in with them, for this instance.
/// Every key is bound to the domain the instance is served at.
/// So moving the instance to another domain makes every key invalid.
///
/// What a ceremony asked is handed back to be held in the accounts' store,
/// so the browser's answer can be checked on whichever instance it reaches.
#[derive(Debug, Clone)]
pub struct KeyCeremonies {
    webauthn: Webauthn,
    sealing: Arc<Aes256Gcm>,
}

/// What a ceremony asked, written down to be held until the browser answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedInCeremony(pub String);

/// The key that seals a sign-in by passkey while it is in progress.
/// Every instance that serves the same accounts must be given the same key.
/// Otherwise a sign-in begun on one instance cannot be finished on another.
#[derive(Clone)]
pub struct SealingKey(Aes256Gcm);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a sealing key is {} hexadecimal digits", SealingKey::BYTES * 2)]
pub struct InvalidSealingKey;

impl SealingKey {
    const BYTES: usize = 32;

    pub fn from_hex(raw: &str) -> Result<Self, InvalidSealingKey> {
        let bytes = bytes_of(raw.trim()).ok_or(InvalidSealingKey)?;
        if bytes.len() != Self::BYTES {
            return Err(InvalidSealingKey);
        }

        Aes256Gcm::new_from_slice(&bytes)
            .map(Self)
            .map_err(|_| InvalidSealingKey)
    }

    /// A key drawn at random, which only this instance knows.
    fn drawn() -> Self {
        let mut drawn = [0_u8; Self::BYTES];
        getrandom::fill(&mut drawn).expect("the system draws random bytes");

        Self(Aes256Gcm::new_from_slice(&drawn).expect("thirty-two bytes make an AES-256 key"))
    }
}

impl Debug for SealingKey {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("SealingKey(…)")
    }
}

/// A sign-in by passkey in progress, before anybody is known.
/// It holds what webauthn-rs asked, and when.
/// Both are sealed with the instance's sealing key, and handed to the browser, which brings them back.
/// So the server stores nothing for it, and nobody can crowd it out.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SigningIn(String);

impl SigningIn {
    const NONCE: usize = 12;
    const PURPOSE: &[u8] = b"signing in by passkey";

    fn sealed(by: &Aes256Gcm, state: &DiscoverableAuthentication, begun: OffsetDateTime) -> Self {
        let written = serde_json::to_vec(&(state, begun.unix_timestamp()))
            .expect("what is asked is plain data");
        let nonce = Nonce::<Aes256Gcm>::try_generate().expect("the system draws a nonce");
        let sealed = by
            .encrypt(
                &nonce,
                Payload {
                    msg: &written,
                    aad: Self::PURPOSE,
                },
            )
            .expect("AES-GCM seals what is asked");

        Self(hex(&[nonce.as_slice(), &sealed].concat()))
    }

    fn unsealed(&self, by: &Aes256Gcm) -> Option<(DiscoverableAuthentication, OffsetDateTime)> {
        let bytes = bytes_of(&self.0)?;
        if bytes.len() < Self::NONCE {
            return None;
        }
        let (nonce, sealed) = bytes.split_at(Self::NONCE);
        let nonce = Nonce::<Aes256Gcm>::try_from(nonce).ok()?;
        let written = by
            .decrypt(
                &nonce,
                Payload {
                    msg: sealed,
                    aad: Self::PURPOSE,
                },
            )
            .ok()?;
        let (state, begun): (DiscoverableAuthentication, i64) =
            serde_json::from_slice(&written).ok()?;

        Some((state, OffsetDateTime::from_unix_timestamp(begun).ok()?))
    }

    pub fn told(told: &str) -> Self {
        Self(told.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The digest the sign-in is kept under once it was used.
    pub(crate) fn digest(&self) -> TokenDigest {
        TokenDigest::of(&self.0)
    }
}

impl Debug for SigningIn {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("SigningIn(…)")
    }
}

/// A key being made, as webauthn-rs asked for it: a passkey or a security key.
#[derive(Debug, Serialize, Deserialize)]
enum Registration {
    Passkey(PasskeyRegistration),
    SecurityKey(SecurityKeyRegistration),
}

/// Why the browser's answer does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CeremonyFailed {
    #[error("nothing is under way for this account; begin again")]
    NothingUnderWay,
    #[error("this answer is no key's for this instance")]
    Refused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InvalidPublicUrl {
    #[error("it is no address, such as https://weaveling.example.com")]
    NoUrl,
    #[error("browsers make keys only over https, or over http at localhost")]
    NotSecure,
    #[error("keys are bound to a domain name, not to an IP address")]
    NoDomain,
    #[error(
        "it names more than where the instance is served: a path, a query, a fragment or credentials"
    )]
    MoreThanTheOrigin,
}

impl KeyCeremonies {
    const NAME: &str = "Weaveling";
    /// How long a ceremony may take, from asking the browser to its answer.
    pub(crate) const LASTS: Duration = Duration::minutes(5);

    /// The ceremonies of an instance served at this public address.
    /// That is the address the browser shows, not the one the server listens on.
    /// A sign-in by passkey is sealed with a key drawn at random, until `sealing_sign_ins_with` gives the one every instance shares.
    pub fn serving_at(public_url: &str) -> Result<Self, InvalidPublicUrl> {
        let url = Url::parse(public_url.trim()).map_err(|_| InvalidPublicUrl::NoUrl)?;
        if !url.has_host() {
            return Err(InvalidPublicUrl::NoUrl);
        }
        let domain = url.domain().ok_or(InvalidPublicUrl::NoDomain)?.to_owned();
        match url.scheme() {
            "https" => {}
            "http" if domain == "localhost" => {}
            "http" => return Err(InvalidPublicUrl::NotSecure),
            _ => return Err(InvalidPublicUrl::NoUrl),
        }
        if url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(InvalidPublicUrl::MoreThanTheOrigin);
        }

        WebauthnBuilder::new(&domain, &url)
            .and_then(|builder| builder.rp_name(Self::NAME).build())
            .map(|webauthn| Self {
                webauthn,
                sealing: Arc::new(SealingKey::drawn().0),
            })
            .map_err(|_| InvalidPublicUrl::NoUrl)
    }

    /// The same ceremonies, sealing sign-ins by passkey with the key every instance shares.
    pub fn sealing_sign_ins_with(self, key: SealingKey) -> Self {
        Self {
            sealing: Arc::new(key.0),
            ..self
        }
    }

    /// Asks the browser to make a key in the given role.
    /// Returns what the browser is asked, and what is to be held until it answers.
    /// The new key must not be one of the keys the account already holds.
    ///
    /// A passkey signs in alone.
    /// So it must verify its user, and be stored on the device so it can be found without typing an address.
    ///
    /// A key for the second step is asked for without credProtect.
    /// Browsers refuse credProtect for a key that is not resident and only prefers to verify its user.
    /// A second step after the password does not need it anyway.
    pub(crate) fn begin_adding(
        &self,
        account: &AccountId,
        role: KeyRole,
        user_name: &str,
        display_name: &str,
        held: &[KeyCredential],
    ) -> (Value, AskedInCeremony) {
        let exclude: Vec<CredentialID> = held
            .iter()
            .map(|credential| CredentialID::from(credential.id.clone()))
            .collect();
        let (asked, state) = match role {
            KeyRole::Primary => {
                let (asked, state) = self
                    .webauthn
                    .start_passkey_registration(
                        account.as_uuid(),
                        user_name,
                        display_name,
                        Some(exclude),
                    )
                    .expect("a passkey registration begins for any account");
                let mut asked =
                    serde_json::to_value(asked).expect("what a browser is asked is plain data");
                asked["publicKey"]["authenticatorSelection"]["residentKey"] = "required".into();
                asked["publicKey"]["authenticatorSelection"]["requireResidentKey"] = true.into();

                (asked, Registration::Passkey(state))
            }
            KeyRole::SecondFactor => {
                let (mut asked, state) = self
                    .webauthn
                    .start_securitykey_registration(
                        account.as_uuid(),
                        user_name,
                        display_name,
                        Some(exclude),
                        None,
                        None,
                    )
                    .expect("a security key registration begins for any account");
                if let Some(extensions) = asked.public_key.extensions.as_mut() {
                    extensions.cred_protect = None;
                }

                (
                    serde_json::to_value(asked).expect("what a browser is asked is plain data"),
                    Registration::SecurityKey(state),
                )
            }
        };

        (asked, written(&state))
    }

    /// Finishes adding a key with the browser's answer to what was asked.
    /// Returns the credential to keep, or why there is none.
    pub(crate) fn finish_adding(
        &self,
        asked: &AskedInCeremony,
        answer: &Value,
    ) -> Result<(KeyRole, KeyCredential), CeremonyFailed> {
        let state: Registration = read_back(asked)?;
        let answer: RegisterPublicKeyCredential =
            serde_json::from_value(answer.clone()).map_err(|_| CeremonyFailed::Refused)?;
        let (role, credential) = match state {
            Registration::Passkey(state) => (
                KeyRole::Primary,
                self.webauthn
                    .finish_passkey_registration(&answer, &state)
                    .map(Credential::from),
            ),
            Registration::SecurityKey(state) => (
                KeyRole::SecondFactor,
                self.webauthn
                    .finish_securitykey_registration(&answer, &state)
                    .map(Credential::from),
            ),
        };
        let credential = credential.map_err(|_| CeremonyFailed::Refused)?;

        Ok((
            role,
            KeyCredential {
                id: credential.cred_id.to_vec(),
                written: serde_json::to_string(&credential).expect("a credential is plain data"),
            },
        ))
    }

    /// Asks the browser for a touch of one of the held keys, to answer the second step.
    /// Returns what the browser is asked, and what is to be held until it answers.
    pub(crate) fn begin_answering(
        &self,
        held: &[(KeyId, KeyCredential)],
    ) -> Result<(Value, AskedInCeremony), CeremonyFailed> {
        let keys: Vec<SecurityKey> = held
            .iter()
            .filter_map(|(_, credential)| read(credential))
            .map(SecurityKey::from)
            .collect();
        let (asked, state) = self
            .webauthn
            .start_securitykey_authentication(&keys)
            .map_err(|_| CeremonyFailed::Refused)?;

        Ok((
            serde_json::to_value(asked).expect("what a browser is asked is plain data"),
            written(&state),
        ))
    }

    /// Finishes answering the second step with the browser's answer to what was asked.
    /// Returns the key that answered, and its updated credential with the counter moved on.
    pub(crate) fn finish_answering(
        &self,
        asked: &AskedInCeremony,
        answer: &Value,
        held: &[(KeyId, KeyCredential)],
    ) -> Result<(KeyId, String), CeremonyFailed> {
        let state: SecurityKeyAuthentication = read_back(asked)?;
        let answer: PublicKeyCredential =
            serde_json::from_value(answer.clone()).map_err(|_| CeremonyFailed::Refused)?;
        let answered = self
            .webauthn
            .finish_securitykey_authentication(&answer, &state)
            .map_err(|_| CeremonyFailed::Refused)?;
        let (key, credential) = held
            .iter()
            .find(|(_, credential)| credential.id.as_slice() == answered.cred_id().as_slice())
            .and_then(|(key, credential)| Some((*key, read(credential)?)))
            .ok_or(CeremonyFailed::Refused)?;
        let mut renewed = SecurityKey::from(credential);
        renewed.update_credential(&answered);

        Ok((
            key,
            serde_json::to_string(&Credential::from(renewed)).expect("a credential is plain data"),
        ))
    }
}

impl KeyCeremonies {
    /// Asks the browser for any passkey it holds for this instance, without naming anybody.
    /// Returns the id of the sign-in, and what the browser is asked.
    /// The options do not ask for the browser's autofill, which webauthn-rs sets, so a button can ask too.
    pub(crate) fn begin_signing_in(&self, now: OffsetDateTime) -> (SigningIn, Value) {
        let (asked, state) = self
            .webauthn
            .start_discoverable_authentication()
            .expect("a sign-in by passkey begins for anybody");
        let mut asked = serde_json::to_value(asked).expect("what a browser is asked is plain data");
        if let Some(asked) = asked.as_object_mut() {
            asked.remove("mediation");
        }
        (SigningIn::sealed(&self.sealing, &state, now), asked)
    }

    /// Whose passkey the browser's answer names, and which of their credentials.
    /// Nothing is checked yet.
    pub(crate) fn named_by(&self, answer: &Value) -> Result<(AccountId, Vec<u8>), CeremonyFailed> {
        let answer: PublicKeyCredential =
            serde_json::from_value(answer.clone()).map_err(|_| CeremonyFailed::Refused)?;
        let (user, credential) = self
            .webauthn
            .identify_discoverable_authentication(&answer)
            .map_err(|_| CeremonyFailed::Refused)?;

        Ok((AccountId::from(user), credential.to_vec()))
    }

    /// Finishes the sign-in with the browser's answer and the passkey it names.
    /// Returns the passkey's updated credential, with its counter moved on, and when the sign-in began.
    ///
    /// What was asked comes back sealed from the browser, so the server does not keep it while the sign-in is in progress.
    /// That the sign-in counts only once is for the caller to note, once the answer was checked here.
    pub(crate) fn finish_signing_in(
        &self,
        signing_in: &SigningIn,
        answer: &Value,
        held: &KeyCredential,
        now: OffsetDateTime,
    ) -> Result<(String, OffsetDateTime), CeremonyFailed> {
        let (state, begun) = signing_in
            .unsealed(&self.sealing)
            .filter(|(_, begun)| now - *begun < Self::LASTS)
            .ok_or(CeremonyFailed::NothingUnderWay)?;
        let answer: PublicKeyCredential =
            serde_json::from_value(answer.clone()).map_err(|_| CeremonyFailed::Refused)?;
        let credential = read(held).ok_or(CeremonyFailed::Refused)?;
        let answered = self
            .webauthn
            .finish_discoverable_authentication_v2(&answer, state, &credential)
            .map_err(|_| CeremonyFailed::Refused)?;
        let mut renewed = Passkey::from(credential);
        renewed.update_credential(&answered);

        Ok((
            serde_json::to_string(&Credential::from(renewed)).expect("a credential is plain data"),
            begun,
        ))
    }
}

/// What webauthn-rs asked, written down to be held.
fn written(state: &impl Serialize) -> AskedInCeremony {
    AskedInCeremony(serde_json::to_string(state).expect("what is asked is plain data"))
}

/// What webauthn-rs asked, read back from what was held.
/// What cannot be read back counts as nothing under way, so the ceremony begins again.
fn read_back<S: for<'de> Deserialize<'de>>(asked: &AskedInCeremony) -> Result<S, CeremonyFailed> {
    serde_json::from_str(&asked.0).map_err(|_| CeremonyFailed::NothingUnderWay)
}

fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }

    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
        .collect()
}

fn read(credential: &KeyCredential) -> Option<Credential> {
    serde_json::from_str(&credential.written).ok()
}

#[cfg(test)]
mod tests {
    use webauthn_rs::prelude::Uuid;

    use super::*;

    fn bound_and_shown_as(ceremonies: &KeyCeremonies) -> (String, String) {
        let (challenge, _) = ceremonies
            .webauthn
            .start_passkey_registration(Uuid::nil(), "ada", "Ada", None)
            .expect("a registration can begin");

        (challenge.public_key.rp.id, challenge.public_key.rp.name)
    }

    #[test]
    fn an_instance_served_over_https_binds_keys_to_its_domain() {
        // given: an instance served over https
        let ceremonies =
            KeyCeremonies::serving_at("https://weaveling.example.com").expect("ceremonies");

        // when: a key is about to be made
        let (id, name) = bound_and_shown_as(&ceremonies);

        // then: the key is bound to the domain and shown as Weaveling
        assert_eq!(id, "weaveling.example.com");
        assert_eq!(name, "Weaveling");
    }

    #[test]
    fn an_instance_at_localhost_may_be_served_over_http_and_at_any_port() {
        // given: an instance on the author's own machine
        let ceremonies =
            KeyCeremonies::serving_at(" http://localhost:8080/ \n").expect("ceremonies");

        // when: a key is about to be made
        let (id, _) = bound_and_shown_as(&ceremonies);

        // then: the key is bound to localhost
        assert_eq!(id, "localhost");
    }

    #[test]
    fn an_address_keys_cannot_be_bound_to_is_refused_for_what_is_wrong_with_it() {
        // given: addresses browsers would make no key for, each with its reason
        let refused = [
            ("weaveling.example.com", InvalidPublicUrl::NoUrl),
            ("ftp://weaveling.example.com", InvalidPublicUrl::NoUrl),
            ("http://weaveling.example.com", InvalidPublicUrl::NotSecure),
            ("https://127.0.0.1:8080", InvalidPublicUrl::NoDomain),
            ("http://[::1]:8080", InvalidPublicUrl::NoDomain),
            (
                "https://weaveling.example.com/books",
                InvalidPublicUrl::MoreThanTheOrigin,
            ),
            (
                "https://weaveling.example.com/?at=home",
                InvalidPublicUrl::MoreThanTheOrigin,
            ),
            (
                "https://weaveling.example.com/#top",
                InvalidPublicUrl::MoreThanTheOrigin,
            ),
            (
                "https://ada@weaveling.example.com",
                InvalidPublicUrl::MoreThanTheOrigin,
            ),
        ];

        for (address, reason) in refused {
            // when: the ceremonies are asked for at the address
            let ceremonies = KeyCeremonies::serving_at(address);

            // then: it is refused for that reason
            assert_eq!(ceremonies.err(), Some(reason), "{address}");
        }
    }

    #[test]
    fn a_key_for_the_second_step_is_asked_for_without_credprotect() {
        // given: an instance making keys
        let ceremonies =
            KeyCeremonies::serving_at("https://weaveling.example.com").expect("ceremonies");
        let account = AccountId::generate(clock::at(1_000));

        // when: adding a key begins
        let (asked, _) = ceremonies.begin_adding(
            &account,
            KeyRole::SecondFactor,
            "ada@example.com",
            "Ada",
            &[],
        );

        // then: the browser is asked for no credential protection, which it would refuse
        let extensions = &asked["publicKey"]["extensions"];
        assert!(
            extensions.get("credentialProtectionPolicy").is_none(),
            "{extensions}"
        );
        assert!(
            extensions
                .get("enforceCredentialProtectionPolicy")
                .is_none(),
            "{extensions}"
        );
    }

    #[test]
    fn a_passkey_is_asked_for_kept_on_the_device_and_checking_its_user() {
        // given: an instance making keys
        let ceremonies =
            KeyCeremonies::serving_at("https://weaveling.example.com").expect("ceremonies");
        let account = AccountId::generate(clock::at(1_000));

        // when: adding a passkey begins
        let (asked, _) =
            ceremonies.begin_adding(&account, KeyRole::Primary, "ada@example.com", "Ada", &[]);

        // then: the browser is asked for a resident credential that checks its user
        let selection = &asked["publicKey"]["authenticatorSelection"];
        assert_eq!(selection["residentKey"], "required", "{selection}");
        assert_eq!(selection["requireResidentKey"], true, "{selection}");
        assert_eq!(selection["userVerification"], "required", "{selection}");
    }

    const A_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    fn sealed_sign_in(ceremonies: &KeyCeremonies) -> SigningIn {
        ceremonies.begin_signing_in(clock::at(1_000)).0
    }

    #[test]
    fn a_sign_in_begun_on_one_instance_is_unsealed_on_another_given_the_same_key() {
        // given: two instances sealing with the same key
        let key = SealingKey::from_hex(A_KEY).expect("a key");
        let one = KeyCeremonies::serving_at("https://weaveling.example.com")
            .expect("ceremonies")
            .sealing_sign_ins_with(key.clone());
        let other = KeyCeremonies::serving_at("https://weaveling.example.com")
            .expect("ceremonies")
            .sealing_sign_ins_with(key);

        // when: a sign-in begins on one
        let signing_in = sealed_sign_in(&one);

        // then: the other unseals it
        assert!(signing_in.unsealed(&other.sealing).is_some());
    }

    #[test]
    fn a_sign_in_begun_on_one_instance_is_not_unsealed_on_another_with_a_key_of_its_own() {
        // given: two instances, each with a key drawn at startup
        let one = KeyCeremonies::serving_at("https://weaveling.example.com").expect("ceremonies");
        let other = KeyCeremonies::serving_at("https://weaveling.example.com").expect("ceremonies");

        // when: a sign-in begins on one
        let signing_in = sealed_sign_in(&one);

        // then: only that one unseals it
        assert!(signing_in.unsealed(&one.sealing).is_some());
        assert!(signing_in.unsealed(&other.sealing).is_none());
    }

    #[test]
    fn a_sealing_key_is_sixty_four_hexadecimal_digits() {
        // expect: the digits are read, space around them left out
        assert!(SealingKey::from_hex(&format!(" {A_KEY}\n")).is_ok());
        // and: too few, too many or other characters are refused
        assert_eq!(
            SealingKey::from_hex(&A_KEY[2..]).err(),
            Some(InvalidSealingKey)
        );
        assert_eq!(
            SealingKey::from_hex(&format!("{A_KEY}00")).err(),
            Some(InvalidSealingKey)
        );
        assert_eq!(
            SealingKey::from_hex(&A_KEY.replace('0', "x")).err(),
            Some(InvalidSealingKey)
        );
    }
}
