use accounts_core::{AccountId, Dismissal, SecretsError, TokenDigest};
use futures_util::future;
use transactions::Tried;

use super::{Committing, Secrets};

impl<S: Secrets> Committing<'_, S> {
    pub async fn keep_code(&self, digest: &TokenDigest) -> Result<bool, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let kept = self
                .store
                .keep_code(transaction, digest)
                .await
                .map_err(Tried::Refused)?;

            Ok(kept)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn is_appointed(&self, account: &AccountId) -> Result<bool, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let appointed = self
                .store
                .is_appointed(transaction, account)
                .await
                .map_err(Tried::Refused)?;

            Ok(appointed)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn take_code(&self, digest: &TokenDigest) -> Result<bool, SecretsError> {
        self.take_code_for(digest, &AccountId::generate(clock::at(1)))
            .await
    }

    pub async fn take_code_for(
        &self,
        digest: &TokenDigest,
        account: &AccountId,
    ) -> Result<bool, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let done = self
                .store
                .take_code(transaction, digest, account)
                .await
                .map_err(Tried::Refused)?;

            Ok(done)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn appoint(&self, account: &AccountId) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .appoint(transaction, account)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn dismiss(&self, account: &AccountId) -> Result<Dismissal, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let done = self
                .store
                .dismiss(transaction, account)
                .await
                .map_err(Tried::Refused)?;

            Ok(done)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn hold_code(
        &self,
        digest: &TokenDigest,
        account: &AccountId,
    ) -> Result<bool, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let held = self
                .store
                .hold_code(transaction, digest, account)
                .await
                .map_err(Tried::Refused)?;

            Ok(held)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }
}

pub async fn a_kept_code_is_held_until_taken_and_no_other_is<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a kept code
    secrets
        .keep_code(&super::a_digest("first"))
        .await
        .expect("keeping should succeed");

    // then: it is held however often it is looked at
    for _ in 0..2 {
        assert!(
            secrets
                .holds_code(&super::a_digest("first"))
                .await
                .expect("looking should succeed"),
            "looking at a code does not use it up"
        );
    }
    // and: no other code is held
    assert!(
        !secrets
            .holds_code(&super::a_digest("second"))
            .await
            .expect("looking should succeed")
    );
    // when: it is taken
    secrets
        .take_code(&super::a_digest("first"))
        .await
        .expect("taking should succeed");
    // then: it is held no more
    assert!(
        !secrets
            .holds_code(&super::a_digest("first"))
            .await
            .expect("looking should succeed")
    );
}

pub async fn a_kept_code_is_taken_once<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a kept code
    secrets
        .keep_code(&super::a_digest("first"))
        .await
        .expect("keeping should succeed");

    // then: it is taken
    assert!(
        secrets
            .take_code(&super::a_digest("first"))
            .await
            .expect("taking should succeed")
    );
    // and: not a second time
    assert!(
        !secrets
            .take_code(&super::a_digest("first"))
            .await
            .expect("taking should succeed"),
        "a code makes one operator, used once"
    );
}

pub async fn only_the_latest_code_kept_can_be_taken<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: two codes kept one after the other
    for digest in ["first", "second"] {
        secrets
            .keep_code(&super::a_digest(digest))
            .await
            .expect("keeping should succeed");
    }

    // then: the first is taken no more
    assert!(
        !secrets
            .take_code(&super::a_digest("first"))
            .await
            .expect("taking should succeed"),
        "a code logged at an earlier start is good no longer"
    );
    // and: the latest is taken
    assert!(
        secrets
            .take_code(&super::a_digest("second"))
            .await
            .expect("taking should succeed")
    );
}

pub async fn no_code_is_kept_once_someone_is_an_operator<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: an operator
    super::an_operator_appointed_at(secrets, 1_000).await;

    // when: a code is kept
    let kept = secrets
        .keep_code(&super::a_digest("first"))
        .await
        .expect("keeping should succeed");

    // then: it is not kept
    assert!(
        !kept,
        "a second instance starting after the first operator was made draws no code beside them"
    );
    // and: it is not held
    assert!(
        !secrets
            .holds_code(&super::a_digest("first"))
            .await
            .expect("asking should succeed")
    );
}

pub async fn a_code_kept_before_someone_became_an_operator_is_taken_no_more<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a kept code
    assert!(
        secrets
            .keep_code(&super::a_digest("first"))
            .await
            .expect("keeping should succeed")
    );
    // and: an operator appointed since
    super::an_operator_appointed_at(secrets, 1_000).await;

    // then: the code is taken no more
    assert!(
        !secrets
            .take_code(&super::a_digest("first"))
            .await
            .expect("taking should succeed"),
        "the code is for the first operator only, so once there is one it lets nobody in"
    );
}

pub async fn an_operator_is_appointed_until_dismissed<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: two operators and an account never appointed
    let ada = super::an_operator_appointed_at(secrets, 1_000).await;
    let grace = super::an_operator_appointed_at(secrets, 2_000).await;
    let nobody = AccountId::generate(clock::at(3_000));

    // when: one operator is dismissed
    secrets
        .dismiss(&grace)
        .await
        .expect("dismissing should succeed");

    // then: the other is still appointed
    assert!(
        secrets
            .is_appointed(&ada)
            .await
            .expect("asking should succeed")
    );
    // and: the dismissed one is not
    assert!(
        !secrets
            .is_appointed(&grace)
            .await
            .expect("asking should succeed")
    );
    // and: nor the one never appointed
    assert!(
        !secrets
            .is_appointed(&nobody)
            .await
            .expect("asking should succeed")
    );
}

pub async fn no_code_kept_takes_nothing<S: Secrets>(secrets: &Committing<'_, S>) {
    // expect: taking a code where none is kept takes nothing
    assert!(
        !secrets
            .take_code(&super::a_digest("first"))
            .await
            .expect("taking should succeed")
    );
}

pub async fn a_code_taken_by_many_at_once_goes_to_one<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a kept code
    secrets
        .keep_code(&super::a_digest("first"))
        .await
        .expect("keeping should succeed");

    // when: many take it at once
    let digest = super::a_digest("first");
    let taken = future::join_all((0..20).map(|_| secrets.take_code(&digest))).await;

    // then: one of them gets it
    assert_eq!(
        taken
            .iter()
            .filter(|taken| matches!(taken, Ok(true)))
            .count(),
        1,
        "two sent together must not both find the code before either takes it"
    );
}

pub async fn nobody_is_an_operator_until_appointed<S: Secrets>(secrets: &Committing<'_, S>) {
    // expect: nobody is an operator at first
    assert!(
        !secrets
            .any_appointed()
            .await
            .expect("reading should succeed")
    );

    // when: an account is appointed
    secrets
        .appoint(&AccountId::generate(clock::at(1_000)))
        .await
        .expect("appointing should succeed");

    // then: there is an operator
    assert!(
        secrets
            .any_appointed()
            .await
            .expect("reading should succeed")
    );
}

pub async fn appointing_twice_is_appointing_once<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: an account
    let account = AccountId::generate(clock::at(1_000));

    // when: it is appointed twice
    for _ in 0..2 {
        secrets
            .appoint(&account)
            .await
            .expect("appointing again should succeed too");
    }

    // then: there is an operator
    assert!(
        secrets
            .any_appointed()
            .await
            .expect("reading should succeed")
    );
}

pub async fn one_of_two_operators_is_dismissed<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: two operators
    let ada = super::an_operator_appointed_at(secrets, 1_000).await;
    let grace = super::an_operator_appointed_at(secrets, 2_000).await;

    // then: dismissing one dismisses it
    assert_eq!(
        secrets
            .dismiss(&ada)
            .await
            .expect("dismissing should succeed"),
        Dismissal::Dismissed
    );
    // and: dismissing it again finds it not appointed
    assert_eq!(
        secrets
            .dismiss(&ada)
            .await
            .expect("dismissing should succeed"),
        Dismissal::NotAppointed,
        "she was dismissed, so the next dismissal finds her gone"
    );
    // and: dismissing the other finds it the last one
    assert_eq!(
        secrets
            .dismiss(&grace)
            .await
            .expect("dismissing should succeed"),
        Dismissal::LastOne
    );
}

pub async fn the_last_operator_is_kept<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a single operator
    let ada = super::an_operator_appointed_at(secrets, 1_000).await;

    // then: dismissing it finds it the last one
    assert_eq!(
        secrets
            .dismiss(&ada)
            .await
            .expect("dismissing should succeed"),
        Dismissal::LastOne
    );
    // and: there is still an operator
    assert!(
        secrets
            .any_appointed()
            .await
            .expect("reading should succeed")
    );
}

pub async fn someone_never_appointed_is_not_dismissed<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: two operators
    let _ada = super::an_operator_appointed_at(secrets, 1_000).await;
    let _grace = super::an_operator_appointed_at(secrets, 2_000).await;

    // then: dismissing an account never appointed finds it not appointed
    assert_eq!(
        secrets
            .dismiss(&AccountId::generate(clock::at(3_000)))
            .await
            .expect("dismissing should succeed"),
        Dismissal::NotAppointed
    );
}

pub async fn operators_dismissed_all_at_once_leave_one<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: three operators
    let mut everyone = Vec::new();
    for seconds in 1..=3 {
        everyone.push(super::an_operator_appointed_at(secrets, seconds * 1_000).await);
    }

    // when: all of them are dismissed at once
    let dismissals =
        future::join_all(everyone.iter().map(|account| secrets.dismiss(account))).await;

    // then: all but one are dismissed
    let told: Vec<Dismissal> = dismissals
        .into_iter()
        .map(|dismissal| dismissal.expect("dismissing should succeed"))
        .collect();
    assert_eq!(
        told.iter()
            .filter(|told| **told == Dismissal::Dismissed)
            .count(),
        2,
        "two operators taking each other's role at once must not both count two and leave none: {told:?}; more than a few at once would each be let through one by one, past the tries a transaction is given"
    );
    // and: one is the last
    assert_eq!(
        told.iter()
            .filter(|told| **told == Dismissal::LastOne)
            .count(),
        1
    );
    // and: there is still an operator
    assert!(
        secrets
            .any_appointed()
            .await
            .expect("reading should succeed")
    );
}

pub async fn a_code_kept_or_taken_in_a_transaction_that_is_dropped_is_as_it_was<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a kept code
    secrets
        .keep_code(&TokenDigest::kept("kept".to_owned()))
        .await
        .expect("keeping a code should succeed");
    // and: in a transaction it taken and another kept
    let mut transaction = secrets.begun().await.expect("beginning should succeed");
    let store = secrets.store;
    store
        .take_code(
            &mut transaction,
            &TokenDigest::kept("kept".to_owned()),
            &AccountId::generate(clock::at(1)),
        )
        .await
        .expect("taking a code should succeed");
    store
        .keep_code(&mut transaction, &TokenDigest::kept("another".to_owned()))
        .await
        .expect("keeping a code should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: the first is still held
    assert!(
        secrets
            .holds_code(&TokenDigest::kept("kept".to_owned()))
            .await
            .expect("reading should succeed")
    );
    // and: the other is not
    assert!(
        !secrets
            .holds_code(&TokenDigest::kept("another".to_owned()))
            .await
            .expect("reading should succeed")
    );
}

pub async fn a_code_held_for_the_first_to_sign_up_with_it_is_taken_by_nobody_else(
    secrets: &Committing<'_, impl Secrets>,
) {
    // given: a code kept
    let code = TokenDigest::kept("the code".to_owned());
    secrets
        .keep_code(&code)
        .await
        .expect("keeping a code should succeed");
    let ada = AccountId::generate(clock::at(1_000));
    let grace = AccountId::generate(clock::at(2_000));

    // when: it is held for the first to sign up with it, and then for another
    let first = secrets
        .hold_code(&code, &ada)
        .await
        .expect("holding should succeed");
    let second = secrets
        .hold_code(&code, &grace)
        .await
        .expect("holding should succeed");

    // then: it is held for the first alone
    assert!(first);
    assert!(!second, "a code held for one is held for nobody else");
    // and: nobody else takes it
    assert!(
        !secrets
            .take_code_for(&code, &grace)
            .await
            .expect("taking should succeed")
    );
    // and: the one it is held for does
    assert!(
        secrets
            .take_code_for(&code, &ada)
            .await
            .expect("taking should succeed")
    );
}

pub async fn a_code_kept_anew_is_held_for_nobody(secrets: &Committing<'_, impl Secrets>) {
    // given: a code held for an account
    let ada = AccountId::generate(clock::at(1_000));
    secrets
        .keep_code(&TokenDigest::kept("the first".to_owned()))
        .await
        .expect("keeping a code should succeed");
    assert!(
        secrets
            .hold_code(&TokenDigest::kept("the first".to_owned()), &ada)
            .await
            .expect("holding should succeed")
    );

    // when: a code is kept anew, as at a restart
    let anew = TokenDigest::kept("the second".to_owned());
    secrets
        .keep_code(&anew)
        .await
        .expect("keeping a code should succeed");

    // then: it is held for nobody, so another may sign up with it
    assert!(
        secrets
            .hold_code(&anew, &AccountId::generate(clock::at(2_000)))
            .await
            .expect("holding should succeed")
    );
}
