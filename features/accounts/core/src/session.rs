use std::fmt::{self, Debug, Formatter};

use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};

use crate::id::AccountId;

pub struct SessionToken(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TokenDigest(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    SecondFactorOwed,
    SignedIn,
    DeletionPending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub account: AccountId,
    pub stage: Stage,
    pub begun: OffsetDateTime,
    pub until: OffsetDateTime,
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl SessionToken {
    const BYTES: usize = 32;

    pub fn drawn() -> Self {
        let mut drawn = [0_u8; Self::BYTES];
        getrandom::fill(&mut drawn).expect("the system draws random bytes");

        Self(hex(&drawn))
    }

    /// A session token as the browser sends it back in its cookie.
    pub fn sent_back(raw: &str) -> Self {
        Self(raw.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn digest(&self) -> TokenDigest {
        TokenDigest::of(&self.0)
    }
}

impl Debug for SessionToken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(…)")
    }
}

impl TokenDigest {
    pub(crate) fn of(raw: &str) -> Self {
        Self(hex(&Sha256::digest(raw.as_bytes())))
    }

    pub fn kept(digest: String) -> Self {
        Self(digest)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Session {
    /// How long a session signed in lasts at most, however much it is used.
    pub const LASTS: Duration = Duration::days(30);
    /// How long a session signed in lasts unused.
    pub const IDLE_LASTS: Duration = Duration::days(7);
    /// How long a session owing a second factor, or a deletion's answer, lasts.
    pub const OWING_LASTS: Duration = Duration::minutes(10);
    /// How much later a session must run out before using it is written down.
    pub const EXTENDED_AT_LEAST: Duration = Duration::hours(1);

    pub fn begun(account: AccountId, stage: Stage, now: OffsetDateTime) -> Self {
        Self {
            account,
            stage,
            begun: now,
            until: now
                + match stage {
                    Stage::SignedIn => Self::IDLE_LASTS,
                    Stage::SecondFactorOwed | Stage::DeletionPending => Self::OWING_LASTS,
                },
        }
    }

    /// When a session signed in runs out once used now: a week later, but no later than
    /// thirty days after it began. None for a session at another stage, and while that is
    /// less than an hour past when it runs out already.
    pub fn extended_by_use(&self, now: OffsetDateTime) -> Option<OffsetDateTime> {
        if self.stage != Stage::SignedIn {
            return None;
        }
        let until = (now + Self::IDLE_LASTS).min(self.begun + Self::LASTS);

        (until - self.until >= Self::EXTENDED_AT_LEAST).then_some(until)
    }

    pub fn is_over(&self, now: OffsetDateTime) -> bool {
        now > self.until
    }

    pub fn may_act(&self) -> bool {
        self.stage == Stage::SignedIn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn an_account() -> AccountId {
        AccountId::generate(clock::at(1_000))
    }

    #[test]
    fn a_token_is_256_random_bits_written_in_hex() {
        // when: a token is drawn
        let token = SessionToken::drawn();

        // then: it is 64 hex digits
        assert_eq!(token.as_str().len(), 64);
        assert!(
            token
                .as_str()
                .bytes()
                .all(|digit| digit.is_ascii_hexdigit())
        );
        // and: another token drawn is another
        assert_ne!(token.as_str(), SessionToken::drawn().as_str());
    }

    #[test]
    fn only_a_digest_of_the_token_is_kept_and_it_is_the_same_each_time() {
        // given: a token the browser sent back
        let token = SessionToken::sent_back("a token the browser sent");

        // then: its digest is the same each time
        assert_eq!(token.digest(), token.digest());
        // and: another token's digest is another
        assert_ne!(
            token.digest(),
            SessionToken::sent_back("another token").digest()
        );
        // and: the digest is not the token
        assert_ne!(
            token.digest().as_str(),
            token.as_str(),
            "a leaked table must not hold sessions anyone could present"
        );
    }

    #[test]
    fn a_digest_is_sha_256_in_hex() {
        // expect: the digest of a token is its sha 256 in hex
        assert_eq!(
            SessionToken::sent_back("abc").digest().as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_token_never_shows_itself_in_a_log() {
        // given: a token the browser sent back
        let token = SessionToken::sent_back("a token the browser sent");

        // expect: its debug form does not hold it
        assert!(!format!("{token:?}").contains("browser"));
    }

    #[test]
    fn a_session_unused_lasts_seven_days_to_the_second() {
        // given: a session begun
        let session = Session::begun(an_account(), Stage::SignedIn, clock::at(1_000));

        // then: it holds for seven days
        assert!(!session.is_over(clock::at(1_000) + Duration::days(7)));
        // and: is over a second later
        assert!(session.is_over(clock::at(1_000) + Duration::days(7) + Duration::seconds(1)));
    }

    #[test]
    fn a_session_used_runs_out_seven_days_after_its_use() {
        // given: a session begun
        let session = Session::begun(an_account(), Stage::SignedIn, clock::at(1_000));

        // when: it is used two days later
        let used = clock::at(1_000) + Duration::days(2);

        // then: it runs out seven days after that
        assert_eq!(
            session.extended_by_use(used),
            Some(used + Duration::days(7))
        );
    }

    #[test]
    fn a_session_used_again_within_the_hour_is_not_extended() {
        // given: a session begun
        let session = Session::begun(an_account(), Stage::SignedIn, clock::at(1_000));

        // expect: a use within the hour is not written down
        assert_eq!(
            session.extended_by_use(clock::at(1_000) + Duration::minutes(59)),
            None
        );
        // and: one an hour later is
        assert_eq!(
            session.extended_by_use(clock::at(1_000) + Duration::hours(1)),
            Some(clock::at(1_000) + Duration::hours(1) + Duration::days(7))
        );
    }

    #[test]
    fn a_session_used_every_day_still_runs_out_thirty_days_after_it_began() {
        // given: a session used every day for three weeks
        let mut session = Session::begun(an_account(), Stage::SignedIn, clock::at(1_000));
        for day in 1..=22 {
            if let Some(until) = session.extended_by_use(clock::at(1_000) + Duration::days(day)) {
                session.until = until;
            }
        }

        // when: it is used again
        let until = session.extended_by_use(clock::at(1_000) + Duration::days(23));

        // then: it runs out thirty days after it began
        assert_eq!(until, Some(clock::at(1_000) + Duration::days(30)));
        // and: no use takes it further
        session.until = clock::at(1_000) + Duration::days(30);
        assert_eq!(
            session.extended_by_use(clock::at(1_000) + Duration::days(29)),
            None
        );
    }

    #[test]
    fn a_session_owing_its_second_factor_is_not_extended_by_use() {
        // given: a session owing its second factor
        let session = Session::begun(an_account(), Stage::SecondFactorOwed, clock::at(1_000));

        // expect: using it does not extend it
        assert_eq!(
            session.extended_by_use(clock::at(1_000) + Duration::minutes(5)),
            None
        );
    }

    #[test]
    fn a_session_owing_its_second_factor_lasts_ten_minutes() {
        // given: a session owing its second factor
        let session = Session::begun(an_account(), Stage::SecondFactorOwed, clock::at(1_000));

        // then: it holds for ten minutes
        assert!(!session.is_over(clock::at(1_000) + Duration::minutes(10)));
        // and: is over a second later
        assert!(
            session.is_over(clock::at(1_000) + Duration::minutes(10) + Duration::seconds(1)),
            "a password alone keeps the door ajar only while the code is being typed"
        );
    }

    #[test]
    fn only_a_session_signed_in_all_the_way_may_act() {
        // expect: a session signed in may act
        assert!(Session::begun(an_account(), Stage::SignedIn, clock::at(1_000)).may_act());
        // and: one still owing a second factor may not
        assert!(
            !Session::begun(an_account(), Stage::SecondFactorOwed, clock::at(1_000)).may_act(),
            "a password alone, where a second factor is owed, may do nothing but answer it"
        );
    }
}
