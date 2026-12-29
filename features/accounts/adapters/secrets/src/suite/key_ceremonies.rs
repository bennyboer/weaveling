use accounts_core::{AccountId, CeremonyKind, SecretsError, TokenDigest};
use futures_util::future;
use time::OffsetDateTime;
use transactions::Tried;

use super::{Committing, Secrets, a_digest};

impl<S: Secrets> Committing<'_, S> {
    pub async fn hold_ceremony(
        &self,
        account: &AccountId,
        kind: CeremonyKind,
        owing: Option<&TokenDigest>,
        written: &str,
        begun_at: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .hold_ceremony(transaction, account, kind, owing, written, begun_at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn take_ceremony(
        &self,
        account: &AccountId,
        kind: CeremonyKind,
        owing: Option<&TokenDigest>,
    ) -> Result<Option<(String, OffsetDateTime)>, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let taken = self
                .store
                .take_ceremony(transaction, account, kind, owing)
                .await
                .map_err(Tried::Refused)?;

            Ok(taken)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn first_use_of_sign_in(
        &self,
        sign_in: &TokenDigest,
        begun_at: OffsetDateTime,
    ) -> Result<bool, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let first = self
                .store
                .first_use_of_sign_in(transaction, sign_in, begun_at)
                .await
                .map_err(Tried::Refused)?;

            Ok(first)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }
}

fn an_account(seconds: i64) -> AccountId {
    AccountId::generate(clock::at(seconds))
}

async fn held<S: Secrets>(
    secrets: &Committing<'_, S>,
    account: &AccountId,
    kind: CeremonyKind,
    owing: Option<&TokenDigest>,
    written: &str,
    begun_at: i64,
) {
    secrets
        .hold_ceremony(account, kind, owing, written, clock::at(begun_at))
        .await
        .expect("holding should succeed");
}

async fn taken<S: Secrets>(
    secrets: &Committing<'_, S>,
    account: &AccountId,
    kind: CeremonyKind,
    owing: Option<&TokenDigest>,
) -> Option<(String, OffsetDateTime)> {
    secrets
        .take_ceremony(account, kind, owing)
        .await
        .expect("taking should succeed")
}

async fn first_use<S: Secrets>(secrets: &Committing<'_, S>, sign_in: &str, begun_at: i64) -> bool {
    secrets
        .first_use_of_sign_in(&a_digest(sign_in), clock::at(begun_at))
        .await
        .expect("noting the use should succeed")
}

pub async fn a_ceremony_held_is_taken_once_with_what_was_asked_and_when<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a key being added
    let ada = an_account(1_000);
    held(secrets, &ada, CeremonyKind::Adding, None, "asked", 2_000).await;

    // expect: it is taken with what was asked and when it began
    assert_eq!(
        taken(secrets, &ada, CeremonyKind::Adding, None).await,
        Some(("asked".to_owned(), clock::at(2_000)))
    );
    // and: only once
    assert_eq!(taken(secrets, &ada, CeremonyKind::Adding, None).await, None);
}

pub async fn a_ceremony_begun_again_replaces_the_one_before<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a key being added, and adding begun again
    let ada = an_account(1_000);
    held(secrets, &ada, CeremonyKind::Adding, None, "first", 2_000).await;
    held(secrets, &ada, CeremonyKind::Adding, None, "again", 2_100).await;

    // expect: only the later one is taken
    assert_eq!(
        taken(secrets, &ada, CeremonyKind::Adding, None).await,
        Some(("again".to_owned(), clock::at(2_100)))
    );
    assert_eq!(taken(secrets, &ada, CeremonyKind::Adding, None).await, None);
}

pub async fn each_account_holds_a_ceremony_of_each_kind_of_its_own<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: Ada adding a key and answering a second step, and Bea adding a key
    let ada = an_account(1_000);
    let bea = an_account(1_001);
    let session = a_digest("ada's session");
    held(secrets, &ada, CeremonyKind::Adding, None, "ada adds", 2_000).await;
    held(
        secrets,
        &ada,
        CeremonyKind::Answering,
        Some(&session),
        "ada answers",
        2_000,
    )
    .await;
    held(secrets, &bea, CeremonyKind::Adding, None, "bea adds", 2_000).await;

    // expect: each is taken as it was held
    assert_eq!(
        taken(secrets, &bea, CeremonyKind::Adding, None)
            .await
            .map(|(written, _)| written),
        Some("bea adds".to_owned())
    );
    assert_eq!(
        taken(secrets, &ada, CeremonyKind::Answering, Some(&session))
            .await
            .map(|(written, _)| written),
        Some("ada answers".to_owned())
    );
    assert_eq!(
        taken(secrets, &ada, CeremonyKind::Adding, None)
            .await
            .map(|(written, _)| written),
        Some("ada adds".to_owned())
    );
}

pub async fn a_ceremony_held_for_one_session_is_taken_by_that_session_alone<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a touch asked for by one session of Ada
    let ada = an_account(1_000);
    let asking = a_digest("the session that asked");
    let other = a_digest("another session");
    held(
        secrets,
        &ada,
        CeremonyKind::Answering,
        Some(&asking),
        "asked",
        2_000,
    )
    .await;

    // expect: neither another session nor no session takes it
    assert_eq!(
        taken(secrets, &ada, CeremonyKind::Answering, Some(&other)).await,
        None
    );
    assert_eq!(
        taken(secrets, &ada, CeremonyKind::Answering, None).await,
        None
    );
    // and: it stays held for the session that asked
    assert_eq!(
        taken(secrets, &ada, CeremonyKind::Answering, Some(&asking))
            .await
            .map(|(written, _)| written),
        Some("asked".to_owned())
    );
}

pub async fn a_ceremony_taken_by_many_at_once_goes_to_one<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a key being added
    let ada = an_account(1_000);
    held(secrets, &ada, CeremonyKind::Adding, None, "asked", 2_000).await;

    // when: ten answers take it at once
    let takers =
        future::join_all((0..10).map(|_| secrets.take_ceremony(&ada, CeremonyKind::Adding, None)))
            .await;

    // then: exactly one gets it
    assert_eq!(
        takers
            .into_iter()
            .map(|taken| taken.expect("taking should succeed"))
            .filter(Option::is_some)
            .count(),
        1
    );
}

pub async fn a_sign_in_by_passkey_counts_once_even_used_by_many_at_once<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a sign-in used once
    let first = first_use(secrets, "signed in", 2_000).await;

    // when: another is used by ten at once
    let raced = a_digest("raced");
    let racing =
        future::join_all((0..10).map(|_| secrets.first_use_of_sign_in(&raced, clock::at(2_000))))
            .await;

    // then: the first counted, and is told as used
    assert!(first);
    assert!(
        secrets
            .sign_in_used(&a_digest("signed in"))
            .await
            .expect("asking should succeed")
    );
    // and: one never used is not
    assert!(
        !secrets
            .sign_in_used(&a_digest("never"))
            .await
            .expect("asking should succeed")
    );
    // and: using it again does not count
    assert!(!first_use(secrets, "signed in", 2_001).await);
    // and: of the ten, exactly one counted
    assert_eq!(
        racing
            .into_iter()
            .map(|used| used.expect("noting the use should succeed"))
            .filter(|first| *first)
            .count(),
        1
    );
}

pub async fn ceremonies_and_sign_ins_begun_long_ago_are_forgotten_oldest_first_and_the_rest_kept<
    S: Secrets,
>(
    secrets: &Committing<'_, S>,
) {
    // given: three ceremonies and three used sign-ins, begun at 100, 200 and 300
    let accounts = [an_account(1_000), an_account(1_001), an_account(1_002)];
    for (account, begun_at) in accounts.iter().zip([300, 100, 200]) {
        held(
            secrets,
            account,
            CeremonyKind::Adding,
            None,
            "asked",
            begun_at,
        )
        .await;
    }
    for (sign_in, begun_at) in [("late", 300), ("early", 100), ("middle", 200)] {
        first_use(secrets, sign_in, begun_at).await;
    }

    // when: at most one of each begun before 250 is forgotten
    let forgotten = secrets
        .forget_ceremonies_begun_before(clock::at(250), 1)
        .await
        .expect("forgetting should succeed");

    // then: the oldest ceremony and the oldest sign-in are gone
    assert_eq!(forgotten, 2);
    assert_eq!(
        taken(secrets, &accounts[1], CeremonyKind::Adding, None).await,
        None
    );
    assert!(first_use(secrets, "early", 100).await);
    // and: the rest are kept
    assert!(
        taken(secrets, &accounts[2], CeremonyKind::Adding, None)
            .await
            .is_some()
    );
    assert!(
        taken(secrets, &accounts[0], CeremonyKind::Adding, None)
            .await
            .is_some()
    );
    assert!(!first_use(secrets, "middle", 200).await);
    assert!(!first_use(secrets, "late", 300).await);
}
