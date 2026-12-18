use guests_core::{CatalogError, GuestId, GuestSession, GuestSessionToken, GuestSessions};
use time::OffsetDateTime;
use transacting::{Transaction, Transactions, Tried};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Sessions: GuestSessions;

    async fn setup() -> Self;

    fn sessions(&self) -> &Self::Sessions;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Sessions> {
        Committing {
            sessions: self.sessions(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

/// The guests' sessions, each write made in a transaction of its own and committed.
pub struct Committing<'a, S> {
    sessions: &'a S,
    transactions: &'a dyn Transactions,
}

fn unreachable(failure: transacting::Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

impl<S: GuestSessions> Committing<'_, S> {
    async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    async fn open(&self, token: &str, session: &GuestSession) {
        transacting::retrying!(self.transactions, |transaction| {
            self.sessions
                .open(
                    transaction,
                    &GuestSessionToken::sent_back(token).digest(),
                    session,
                )
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("opening should succeed");
    }

    async fn extend(&self, token: &str, until: OffsetDateTime) {
        transacting::retrying!(self.transactions, |transaction| {
            self.sessions
                .extend(
                    transaction,
                    &GuestSessionToken::sent_back(token).digest(),
                    until,
                )
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("extending should succeed");
    }

    async fn end(&self, token: &str) {
        transacting::retrying!(self.transactions, |transaction| {
            self.sessions
                .end(transaction, &GuestSessionToken::sent_back(token).digest())
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("ending should succeed");
    }

    async fn end_those_of(&self, guest: &GuestId, keeping: Option<&str>) {
        let keeping = keeping.map(|token| GuestSessionToken::sent_back(token).digest());
        transacting::retrying!(self.transactions, |transaction| {
            self.sessions
                .end_those_of(transaction, guest, keeping.as_ref())
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("ending should succeed");
    }

    async fn forget_run_out_before(&self, before: OffsetDateTime, at_most: u64) -> u64 {
        transacting::retrying!(self.transactions, |transaction| {
            self.sessions
                .forget_run_out_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("forgetting should succeed")
    }

    async fn find(&self, token: &str) -> Option<GuestSession> {
        self.sessions
            .find(&GuestSessionToken::sent_back(token).digest())
            .await
            .expect("finding should succeed")
    }
}

/// A session of a guest who joined at a time, begun at another.
fn a_session(joined_at: i64, begun_at: i64) -> GuestSession {
    GuestSession::begun(GuestId::generate(clock::at(joined_at)), clock::at(begun_at))
}

pub async fn a_session_opened_is_found_by_its_token_and_no_other(
    sessions: &Committing<'_, impl GuestSessions>,
) {
    // given: priya's sessions on two devices
    let (phone, laptop) = (a_session(1_000, 2_000), a_session(1_000, 3_000));
    sessions.open("phone-token", &phone).await;
    sessions.open("laptop-token", &laptop).await;

    // then: each is found by its own token
    assert_eq!(sessions.find("phone-token").await, Some(phone));
    assert_eq!(sessions.find("laptop-token").await, Some(laptop));
    // and: a token never given finds none
    assert_eq!(sessions.find("nobody's").await, None);
}

pub async fn a_session_extended_runs_out_later_and_never_earlier(
    sessions: &Committing<'_, impl GuestSessions>,
) {
    // given: a session
    let session = a_session(1_000, 2_000);
    sessions.open("phone-token", &session).await;
    let until = |found: Option<GuestSession>| found.map(|session| session.until);

    // when: it is extended
    let later = session.until + time::Duration::days(1);
    sessions.extend("phone-token", later).await;
    // then: it runs out later
    assert_eq!(until(sessions.find("phone-token").await), Some(later));

    // when: it is extended to an earlier time
    sessions.extend("phone-token", session.until).await;
    // then: it still runs out later
    assert_eq!(
        until(sessions.find("phone-token").await),
        Some(later),
        "two uses racing must not cut a session short"
    );

    // when: a session never opened is extended
    sessions.extend("nobody's", later).await;
    // then: no session comes of it
    assert_eq!(sessions.find("nobody's").await, None);
}

pub async fn a_session_ended_is_found_no_more_and_the_others_stay(
    sessions: &Committing<'_, impl GuestSessions>,
) {
    // given: sessions on two devices
    let laptop = a_session(1_000, 3_000);
    sessions.open("phone-token", &a_session(1_000, 2_000)).await;
    sessions.open("laptop-token", &laptop).await;

    // when: the one on the phone is ended, twice
    sessions.end("phone-token").await;
    sessions.end("phone-token").await;

    // then: it is found no more, and the other stays
    assert_eq!(sessions.find("phone-token").await, None);
    assert_eq!(sessions.find("laptop-token").await, Some(laptop));
}

pub async fn a_guest_s_sessions_end_but_the_one_kept_and_another_guest_s_stay(
    sessions: &Committing<'_, impl GuestSessions>,
) {
    // given: priya's sessions on her phone and her laptop, and jonas's on his
    let (priya, jonas) = (
        GuestId::generate(clock::at(1_000)),
        GuestId::generate(clock::at(1_000)),
    );
    let laptop = GuestSession::begun(priya, clock::at(3_000));
    let his = GuestSession::begun(jonas, clock::at(2_000));
    sessions
        .open("phone-token", &GuestSession::begun(priya, clock::at(2_000)))
        .await;
    sessions.open("laptop-token", &laptop).await;
    sessions.open("jonas-token", &his).await;

    // when: her sessions end, all but the one on her laptop
    sessions.end_those_of(&priya, Some("laptop-token")).await;

    // then: the one on her phone is found no more, the laptop's and jonas's stay
    assert_eq!(sessions.find("phone-token").await, None);
    assert_eq!(sessions.find("laptop-token").await, Some(laptop));
    assert_eq!(sessions.find("jonas-token").await, Some(his.clone()));

    // when: all of hers end
    sessions.end_those_of(&priya, None).await;

    // then: the laptop's is found no more either, and jonas's stays
    assert_eq!(sessions.find("laptop-token").await, None);
    assert_eq!(sessions.find("jonas-token").await, Some(his));
}

pub async fn sessions_run_out_before_a_time_are_forgotten_oldest_first_and_no_more_than_asked(
    sessions: &Committing<'_, impl GuestSessions>,
) {
    // given: sessions begun at 1,000, 2,000 and 3,000 seconds
    for (token, begun_at) in [("first", 1_000), ("second", 2_000), ("third", 3_000)] {
        sessions.open(token, &a_session(500, begun_at)).await;
    }
    let ran_out = |begun_at: i64| a_session(500, begun_at).until;

    // when: one of those run out before the third ran out is forgotten
    let forgotten = sessions.forget_run_out_before(ran_out(3_000), 1).await;

    // then: only the oldest went
    assert_eq!(forgotten, 1);
    assert_eq!(sessions.find("first").await, None);
    assert!(sessions.find("second").await.is_some());

    // when: the rest run out before the third ran out are forgotten
    let forgotten = sessions.forget_run_out_before(ran_out(3_000), 10).await;

    // then: the second went, and the third stays
    assert_eq!(forgotten, 1);
    assert_eq!(sessions.find("second").await, None);
    assert!(sessions.find("third").await.is_some());
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    sessions: &Committing<'_, impl GuestSessions>,
) {
    // given: a session opened in a transaction
    let mut transaction = sessions.begun().await;
    sessions
        .sessions
        .open(
            &mut transaction,
            &GuestSessionToken::sent_back("phone-token").digest(),
            &a_session(1_000, 2_000),
        )
        .await
        .expect("opening should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: no session was kept
    assert_eq!(sessions.find("phone-token").await, None);
}

macro_rules! sessions_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::sessions_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::sessions_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! sessions_conformance_tests {
    ($workbench:ty) => {
        $crate::sessions_suite::sessions_conformance_case!(
            $workbench,
            a_session_opened_is_found_by_its_token_and_no_other
        );
        $crate::sessions_suite::sessions_conformance_case!(
            $workbench,
            a_session_extended_runs_out_later_and_never_earlier
        );
        $crate::sessions_suite::sessions_conformance_case!(
            $workbench,
            a_session_ended_is_found_no_more_and_the_others_stay
        );
        $crate::sessions_suite::sessions_conformance_case!(
            $workbench,
            a_guest_s_sessions_end_but_the_one_kept_and_another_guest_s_stay
        );
        $crate::sessions_suite::sessions_conformance_case!(
            $workbench,
            sessions_run_out_before_a_time_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::sessions_suite::sessions_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
    };
}

pub(crate) use {sessions_conformance_case, sessions_conformance_tests};
