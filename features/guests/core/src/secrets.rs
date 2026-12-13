use std::fmt::{self, Debug, Formatter};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash as Phc;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::Semaphore;

use crate::id::{GuestId, GuestInvitationId};

/// How many Argon2 hashes run at the same time; each takes a thread and 19 MiB for tens of milliseconds.
const HASHES_AT_ONCE: usize = 4;

static HASHING: Semaphore = Semaphore::const_new(HASHES_AT_ONCE);

/// The token an invitation's link ends with. It is kept as it is, so the link can be copied again:
/// whoever reads the database reads the copies' text anyway.
#[derive(Clone, PartialEq, Eq)]
pub struct LinkToken(String);

/// The token a guest gets in to their subject with, on any device: drawn when they join and told them once,
/// as the end of their own link. It acts as them, so only its digest is kept.
pub struct AccessToken(String);

/// What is kept of a guest's access token: its SHA-256 digest, so the guest is found again by it
/// without the token being kept. The token is drawn at random, so a fast digest suffices.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccessTokenDigest(String);

/// The token a guest's session is held by, drawn when it begins and kept in their browser's cookie.
pub struct GuestSessionToken(String);

/// What is kept of a guest's session token: its SHA-256 digest, by which the session is found.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GuestSessionDigest(String);

/// The token a guest invitation mail forgets whoever it was meant for with. It is drawn for an invitation
/// made for an address, and written with the invitation before its secret, so the invitation is found by it
/// without a list. It is kept as it is, as the link's token is, so a mail sent again tells it again.
/// It never lets anyone in.
#[derive(Clone, PartialEq, Eq)]
pub struct ForgetToken {
    invitation: GuestInvitationId,
    secret: String,
}

/// The token a mail signs a guest in with, once: drawn for each mail and told only in it, written with the guest
/// it is for before its secret, so the guest is found by it without a list. Only the digest of its secret is kept.
pub struct OneTimeToken {
    guest: GuestId,
    secret: String,
}

/// What is kept of a one-time token: the SHA-256 digest of its secret.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OneTimeTokenDigest(String);

/// What stands between the guest or the invitation and the secret in a token as it is written.
const ONE_TIME_TOKEN_SEPARATOR: char = '.';

/// The password an invitation asks for, as whoever issued it gave it, before it is digested.
pub struct InvitationPassword(String);

/// What is kept of an invitation's password: only its Argon2 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordDigest(String);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InvalidPassword {
    #[error("an invitation's password says something")]
    Blank,
    #[error("an invitation's password is at most {max} characters, got {actual}")]
    TooLong { max: usize, actual: usize },
}

/// Bytes drawn for a token, so it cannot be guessed.
const TOKEN_BYTES: usize = 24;

/// A token drawn at random, written as hex.
fn drawn_token() -> String {
    let mut drawn = [0_u8; TOKEN_BYTES];
    getrandom::fill(&mut drawn).expect("the system draws random bytes");

    hex(&drawn)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl LinkToken {
    pub fn drawn() -> Self {
        Self(drawn_token())
    }

    pub fn kept(token: String) -> Self {
        Self(token)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Debug for LinkToken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("LinkToken(…)")
    }
}

impl AccessToken {
    pub fn drawn() -> Self {
        Self(drawn_token())
    }

    /// An access token as someone gave it, following their own link.
    pub fn given(token: &str) -> Self {
        Self(token.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn digest(&self) -> AccessTokenDigest {
        AccessTokenDigest(hex(&Sha256::digest(self.0.as_bytes())))
    }
}

impl Debug for AccessToken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("AccessToken(…)")
    }
}

impl AccessTokenDigest {
    pub fn kept(digest: String) -> Self {
        Self(digest)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl GuestSessionToken {
    pub fn drawn() -> Self {
        Self(drawn_token())
    }

    /// A session token as the browser sends it back in its cookie.
    pub fn sent_back(token: &str) -> Self {
        Self(token.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn digest(&self) -> GuestSessionDigest {
        GuestSessionDigest(hex(&Sha256::digest(self.0.as_bytes())))
    }
}

impl Debug for GuestSessionToken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("GuestSessionToken(…)")
    }
}

impl GuestSessionDigest {
    pub fn kept(digest: String) -> Self {
        Self(digest)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl ForgetToken {
    pub fn drawn(invitation: GuestInvitationId) -> Self {
        Self {
            invitation,
            secret: drawn_token(),
        }
    }

    /// A forget token as it was kept, or as someone gave it following a mail;
    /// none where it names no invitation that could be.
    pub fn given(token: &str) -> Option<Self> {
        let (invitation, secret) = token.split_once(ONE_TIME_TOKEN_SEPARATOR)?;

        Some(Self {
            invitation: invitation.parse().ok()?,
            secret: secret.to_owned(),
        })
    }

    /// The invitation it forgets whoever was meant for.
    pub fn invitation(&self) -> &GuestInvitationId {
        &self.invitation
    }

    /// The token as a mail carries it: the invitation, then the secret.
    pub fn written(&self) -> String {
        format!(
            "{}{ONE_TIME_TOKEN_SEPARATOR}{}",
            self.invitation, self.secret
        )
    }
}

impl Debug for ForgetToken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("ForgetToken(…)")
    }
}

impl OneTimeToken {
    pub fn drawn(guest: GuestId) -> Self {
        Self {
            guest,
            secret: drawn_token(),
        }
    }

    /// A one-time token as someone gave it, following a mail; none where it names no guest that could be.
    pub fn given(token: &str) -> Option<Self> {
        let (guest, secret) = token.split_once(ONE_TIME_TOKEN_SEPARATOR)?;

        Some(Self {
            guest: guest.parse().ok()?,
            secret: secret.to_owned(),
        })
    }

    /// The guest it signs in.
    pub fn guest(&self) -> &GuestId {
        &self.guest
    }

    /// The token as a mail carries it: the guest, then the secret.
    pub fn written(&self) -> String {
        format!("{}{ONE_TIME_TOKEN_SEPARATOR}{}", self.guest, self.secret)
    }

    pub fn digest(&self) -> OneTimeTokenDigest {
        OneTimeTokenDigest(hex(&Sha256::digest(self.secret.as_bytes())))
    }
}

impl Debug for OneTimeToken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("OneTimeToken(…)")
    }
}

impl OneTimeTokenDigest {
    pub fn kept(digest: String) -> Self {
        Self(digest)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl InvitationPassword {
    pub const MAX_CHARS: usize = 256;

    /// A password as given; it is short as often as not, since it is passed on to readers, so only blank ones are refused.
    pub fn new(raw: &str) -> Result<Self, InvalidPassword> {
        let actual = raw.chars().count();
        if raw.trim().is_empty() {
            return Err(InvalidPassword::Blank);
        }
        if actual > Self::MAX_CHARS {
            return Err(InvalidPassword::TooLong {
                max: Self::MAX_CHARS,
                actual,
            });
        }

        Ok(Self(raw.to_owned()))
    }

    /// Digests it outside the async runtime, waiting its turn.
    pub async fn digested(self) -> PasswordDigest {
        let _turn = HASHING
            .acquire()
            .await
            .expect("the hashing's turns are never closed");

        tokio::task::spawn_blocking(move || {
            let digest: Phc = Argon2::default()
                .hash_password(self.0.as_bytes())
                .expect("Argon2 with its default parameters hashes any password");

            PasswordDigest(digest.to_string())
        })
        .await
        .expect("hashing never panics")
    }
}

impl Debug for InvitationPassword {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("InvitationPassword(…)")
    }
}

impl PasswordDigest {
    pub fn kept(phc: String) -> Self {
        Self(phc)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the tried password is the one digested.
    pub fn admits(&self, tried: &str) -> bool {
        Argon2::default()
            .verify_password(tried.as_bytes(), self.0.as_str())
            .is_ok()
    }

    /// Whether the tried password is the one digested, checked outside the async runtime, waiting its turn.
    pub async fn admits_aside(&self, tried: &str) -> bool {
        let _turn = HASHING
            .acquire()
            .await
            .expect("the hashing's turns are never closed");
        let (digest, tried) = (self.clone(), tried.to_owned());

        tokio::task::spawn_blocking(move || digest.admits(&tried))
            .await
            .expect("checking a password never panics")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_drawn_are_long_and_never_alike() {
        // when: two tokens are drawn
        let (one, other) = (LinkToken::drawn(), LinkToken::drawn());

        // then: each is long enough not to be guessed, and they differ
        assert_eq!(one.as_str().len(), 48);
        assert_ne!(one, other);
    }

    #[tokio::test]
    async fn a_password_is_kept_only_as_a_digest_that_admits_it_alone() {
        // when: a password is digested
        let digest = InvitationPassword::new("weft")
            .expect("a short password is fine for an invitation")
            .digested()
            .await;

        // then: the digest is not the password, and admits it alone
        assert!(!digest.as_str().contains("weft"));
        assert!(digest.admits("weft"));
        assert!(!digest.admits("warp"));
    }

    #[test]
    fn an_access_token_is_kept_as_a_digest_that_only_it_leads_to() {
        // given: an access token drawn
        let own = AccessToken::drawn();

        // then: its digest is not its token, and the same token followed again leads to the same digest alone
        assert_ne!(own.digest().as_str(), own.as_str());
        assert_eq!(AccessToken::given(own.as_str()).digest(), own.digest());
        assert_ne!(AccessToken::drawn().digest(), own.digest());
        assert_eq!(format!("{own:?}"), "AccessToken(…)");
    }

    #[test]
    fn a_one_time_token_names_its_guest_and_is_kept_as_a_digest_that_only_it_leads_to() {
        // given: a one-time token drawn for a guest
        let guest = GuestId::generate(clock::at(1_700_000_000));
        let once = OneTimeToken::drawn(guest);

        // when: it is given back as a mail carried it
        let given = OneTimeToken::given(&once.written()).expect("a token written reads back");

        // then: it names the guest, and leads to the same digest alone
        assert_eq!(given.guest(), &guest);
        assert_eq!(given.digest(), once.digest());
        assert_ne!(OneTimeToken::drawn(guest).digest(), once.digest());
        assert_eq!(format!("{once:?}"), "OneTimeToken(…)");
        // and: a token naming no guest that could be is none
        assert!(OneTimeToken::given("guest_nobody.0123").is_none());
        assert!(OneTimeToken::given(&guest.to_string()).is_none());
    }

    #[test]
    fn a_forget_token_names_its_invitation_and_reads_back_as_it_was_written() {
        // given: a forget token drawn for an invitation
        let invitation = GuestInvitationId::generate(clock::at(1_700_000_000));
        let forgetting = ForgetToken::drawn(invitation);

        // when: it is given back as a mail carried it
        let given = ForgetToken::given(&forgetting.written()).expect("a token written reads back");

        // then: it names the invitation, and is the same token, unlike another drawn for it
        assert_eq!(given.invitation(), &invitation);
        assert_eq!(given, forgetting);
        assert_ne!(ForgetToken::drawn(invitation), forgetting);
        assert_eq!(format!("{forgetting:?}"), "ForgetToken(…)");
        // and: a token naming no invitation that could be is none
        assert!(ForgetToken::given("guest_invitation_nothing.0123").is_none());
        assert!(ForgetToken::given(&invitation.to_string()).is_none());
    }

    #[test]
    fn a_blank_password_or_one_too_long_is_refused() {
        // expect: refused
        assert_eq!(
            InvitationPassword::new("  ").err(),
            Some(InvalidPassword::Blank)
        );
        assert!(matches!(
            InvitationPassword::new(&"a".repeat(InvitationPassword::MAX_CHARS + 1)),
            Err(InvalidPassword::TooLong { .. })
        ));
    }
}
