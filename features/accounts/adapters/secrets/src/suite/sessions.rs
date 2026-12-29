use accounts_core::{SecretsError, Session, SessionToken, Stage, TokenDigest};
use time::{Duration, OffsetDateTime};
use transactions::Tried;

use super::{Committing, Secrets};

impl<S: Secrets> Committing<'_, S> {
    pub async fn open(&self, digest: &TokenDigest, session: &Session) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .open(transaction, digest, session)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn extend(
        &self,
        digest: &TokenDigest,
        until: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .extend(transaction, digest, until)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn keep_newest_of(
        &self,
        account: &accounts_core::AccountId,
        owing: bool,
        keep: usize,
    ) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .keep_newest_of(transaction, account, owing, keep)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn end(&self, digest: &TokenDigest) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .end(transaction, digest)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }
}

pub async fn an_opened_session_is_found_by_its_tokens_digest_until_it_ends<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a session opened under a token's digest
    let token = SessionToken::drawn();
    let session = super::a_session(Stage::SignedIn);
    secrets
        .open(&token.digest(), &session)
        .await
        .expect("opening should succeed");

    // then: the token sent back finds it
    assert_eq!(
        secrets
            .find(&SessionToken::sent_back(token.as_str()).digest())
            .await
            .expect("finding should succeed"),
        Some(session)
    );

    // when: it ends
    secrets
        .end(&token.digest())
        .await
        .expect("closing should succeed");
    // then: it is found no more
    assert_eq!(
        secrets
            .find(&token.digest())
            .await
            .expect("finding should succeed"),
        None
    );
}

pub async fn a_token_nobody_was_given_finds_nothing<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: an opened session
    secrets
        .open(
            &SessionToken::drawn().digest(),
            &super::a_session(Stage::SignedIn),
        )
        .await
        .expect("opening should succeed");

    // then: a token nobody was given finds nothing
    assert_eq!(
        secrets
            .find(&SessionToken::drawn().digest())
            .await
            .expect("finding should succeed"),
        None
    );
}

pub async fn each_stage_is_kept_as_it_was<S: Secrets>(secrets: &Committing<'_, S>) {
    // expect: a session opened at either stage is found at that stage
    for stage in [Stage::SignedIn, Stage::SecondFactorOwed] {
        let token = SessionToken::drawn();
        secrets
            .open(&token.digest(), &super::a_session(stage))
            .await
            .expect("opening should succeed");

        assert_eq!(
            secrets
                .find(&token.digest())
                .await
                .expect("finding should succeed")
                .map(|session| session.stage),
            Some(stage),
            "a session owing its second factor must never come back signed in"
        );
    }
}

pub async fn ending_one_session_leaves_the_others_open<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: two open sessions
    let phone = SessionToken::drawn();
    let laptop = SessionToken::drawn();
    for token in [&phone, &laptop] {
        secrets
            .open(&token.digest(), &super::a_session(Stage::SignedIn))
            .await
            .expect("opening should succeed");
    }

    // when: one of them ends
    secrets
        .end(&phone.digest())
        .await
        .expect("closing should succeed");
    // and: a session never opened ends
    secrets
        .end(&SessionToken::drawn().digest())
        .await
        .expect("ending a session never opened is harmless");

    // then: the other is still open
    assert!(
        secrets
            .find(&laptop.digest())
            .await
            .expect("finding should succeed")
            .is_some()
    );
}

pub async fn a_session_extended_runs_out_later_and_never_earlier<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an open session
    let token = SessionToken::drawn();
    let session = super::a_session(Stage::SignedIn);
    secrets
        .open(&token.digest(), &session)
        .await
        .expect("opening should succeed");
    let until = |secrets_found: Option<Session>| secrets_found.map(|session| session.until);

    // when: it is extended
    let later = session.until + Duration::days(1);
    secrets
        .extend(&token.digest(), later)
        .await
        .expect("extending should succeed");
    // then: it runs out later
    assert_eq!(
        until(
            secrets
                .find(&token.digest())
                .await
                .expect("finding should succeed")
        ),
        Some(later)
    );

    // when: it is extended to an earlier time
    secrets
        .extend(&token.digest(), session.until)
        .await
        .expect("extending should succeed");
    // then: it still runs out later
    assert_eq!(
        until(
            secrets
                .find(&token.digest())
                .await
                .expect("finding should succeed")
        ),
        Some(later),
        "two uses racing must not cut a session short"
    );

    // when: a session never opened is extended
    let stranger = SessionToken::drawn();
    secrets
        .extend(&stranger.digest(), later)
        .await
        .expect("extending a session never opened is harmless");
    // then: no session comes of it
    assert_eq!(
        secrets
            .find(&stranger.digest())
            .await
            .expect("finding should succeed"),
        None
    );
}

pub async fn an_account_keeping_its_newest_sessions_ends_the_older_ones_and_no_one_elses<
    S: Secrets,
>(
    secrets: &Committing<'_, S>,
) {
    // given: three sessions of an account, begun one after another, and one of another account
    let mine = super::a_session(Stage::SignedIn);
    let begun = |seconds: i64| Session {
        begun: mine.begun + Duration::seconds(seconds),
        ..mine.clone()
    };
    for (digest, session) in [
        ("first", begun(1)),
        ("second", begun(2)),
        ("third", begun(3)),
    ] {
        secrets
            .open(&super::a_digest(digest), &session)
            .await
            .expect("opening should succeed");
    }
    let theirs = Session {
        account: accounts_core::AccountId::generate(clock::at(2_000)),
        ..mine.clone()
    };
    secrets
        .open(&super::a_digest("theirs"), &theirs)
        .await
        .expect("opening should succeed");

    // when: the account keeps its newest two
    secrets
        .keep_newest_of(&mine.account, false, 2)
        .await
        .expect("keeping should succeed");

    // then: its first session is ended
    let found = |digest: &'static str| async move {
        secrets
            .find(&super::a_digest(digest))
            .await
            .expect("finding should succeed")
            .is_some()
    };
    assert!(!found("first").await);
    // and: the newer two and the other account's are left
    assert!(found("second").await);
    assert!(found("third").await);
    assert!(found("theirs").await);
}

pub async fn sessions_owing_a_second_factor_are_kept_apart_from_the_others<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an account signed in all the way, then owing a second factor twice
    let signed_in = super::a_session(Stage::SignedIn);
    let owing = |seconds: i64| Session {
        stage: Stage::SecondFactorOwed,
        begun: signed_in.begun + Duration::seconds(seconds),
        ..signed_in.clone()
    };
    for (digest, session) in [
        ("signed-in", signed_in.clone()),
        ("first-owing", owing(1)),
        ("second-owing", owing(2)),
    ] {
        secrets
            .open(&super::a_digest(digest), &session)
            .await
            .expect("opening should succeed");
    }
    let found = |digest: &'static str| async move {
        secrets
            .find(&super::a_digest(digest))
            .await
            .expect("finding should succeed")
            .is_some()
    };

    // when: the account keeps its newest one among the sessions owing a second factor
    secrets
        .keep_newest_of(&signed_in.account, true, 1)
        .await
        .expect("keeping should succeed");

    // then: the older one owing is ended
    assert!(!found("first-owing").await);
    // and: the newer one owing and the one signed in all the way are left
    assert!(found("second-owing").await);
    assert!(found("signed-in").await);

    // when: the account keeps its newest one among the others
    secrets
        .keep_newest_of(&signed_in.account, false, 1)
        .await
        .expect("keeping should succeed");

    // then: both are left, though the one owing began later
    assert!(found("second-owing").await);
    assert!(found("signed-in").await);
}
