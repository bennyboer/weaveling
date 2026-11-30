use std::fmt::{self, Debug, Formatter};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash as Phc;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use thiserror::Error;
use tokio::sync::Semaphore;

/// How many Argon2 hashes run at the same time; each takes a thread and 19 MiB for tens of milliseconds.
const HASHES_AT_ONCE: usize = 4;

static HASHING: Semaphore = Semaphore::const_new(HASHES_AT_ONCE);

/// The token an invitation's link ends with. It is kept as it is, so the link can be copied again:
/// whoever reads the database reads the copies' text anyway.
#[derive(Clone, PartialEq, Eq)]
pub struct LinkToken(String);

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

impl LinkToken {
    /// Bytes drawn for a token, so it cannot be guessed.
    const BYTES: usize = 24;

    pub fn drawn() -> Self {
        let mut drawn = [0_u8; Self::BYTES];
        getrandom::fill(&mut drawn).expect("the system draws random bytes");

        Self(drawn.iter().map(|byte| format!("{byte:02x}")).collect())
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
