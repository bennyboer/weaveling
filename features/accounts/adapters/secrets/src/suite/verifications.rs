use accounts_core::{
    AccountId, Attempt, CodeDigest, CodePurpose, PendingVerification, SecretsError,
};
use futures_util::future;
use transactions::Tried;

use super::{Committing, Secrets};

impl<S: Secrets> Committing<'_, S> {
    pub async fn issue(
        &self,
        account: &AccountId,
        purpose: CodePurpose,
        pending: &PendingVerification,
    ) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .issue(transaction, account, purpose, pending)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn attempt(
        &self,
        account: &AccountId,
        purpose: CodePurpose,
        within: u32,
    ) -> Result<Attempt, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let done = self
                .store
                .attempt(transaction, account, purpose, within)
                .await
                .map_err(Tried::Refused)?;

            Ok(done)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn close(
        &self,
        account: &AccountId,
        purpose: CodePurpose,
        code: &str,
    ) -> Result<bool, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let closed = self
                .store
                .close(
                    transaction,
                    account,
                    purpose,
                    &CodeDigest::kept(code.to_owned()),
                )
                .await
                .map_err(Tried::Refused)?;

            Ok(closed)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }
}

pub async fn each_attempt_at_an_issued_code_is_counted_until_it_is_closed<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a code issued to an account
    let account = AccountId::generate(clock::at(1_000));
    secrets
        .issue(
            &account,
            CodePurpose::ConfirmAddress,
            &super::a_pending_code("004217", 1_900),
        )
        .await
        .expect("issuing should succeed");

    // then: each attempt at it is counted
    for tried in 1..=2 {
        assert_eq!(
            secrets
                .attempt(&account, CodePurpose::ConfirmAddress, 5)
                .await
                .expect("attempting should succeed"),
            Attempt::Counted(PendingVerification {
                tried,
                ..super::a_pending_code("004217", 1_900)
            })
        );
    }

    // when: it is closed
    secrets
        .close(&account, CodePurpose::ConfirmAddress, "004217")
        .await
        .expect("closing should succeed");
    // then: there is nothing left to attempt
    assert_eq!(
        secrets
            .attempt(&account, CodePurpose::ConfirmAddress, 5)
            .await
            .expect("attempting should succeed"),
        Attempt::Nothing
    );
}

pub async fn attempts_beyond_the_limit_are_not_counted_but_exhausted<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a code issued to an account
    let account = AccountId::generate(clock::at(1_000));
    secrets
        .issue(
            &account,
            CodePurpose::ConfirmAddress,
            &super::a_pending_code("004217", 1_900),
        )
        .await
        .expect("issuing should succeed");

    // and: attempted up to the limit
    for _ in 0..3 {
        assert!(matches!(
            secrets
                .attempt(&account, CodePurpose::ConfirmAddress, 3)
                .await,
            Ok(Attempt::Counted(_))
        ));
    }

    // then: the next attempt finds it exhausted
    assert_eq!(
        secrets
            .attempt(&account, CodePurpose::ConfirmAddress, 3)
            .await
            .expect("attempting should succeed"),
        Attempt::Exhausted
    );
}

pub async fn attempts_made_at_once_are_counted_one_by_one<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a code issued to an account
    let account = AccountId::generate(clock::at(1_000));
    secrets
        .issue(
            &account,
            CodePurpose::ConfirmAddress,
            &super::a_pending_code("004217", 1_900),
        )
        .await
        .expect("issuing should succeed");

    // when: many attempts are made at once
    let attempts = future::join_all(
        (0..20).map(|_| secrets.attempt(&account, CodePurpose::ConfirmAddress, 5)),
    )
    .await;

    // then: as many are counted as the limit allows
    let counted = attempts
        .iter()
        .filter(|attempt| matches!(attempt, Ok(Attempt::Counted(_))))
        .count();
    assert_eq!(
        counted, 5,
        "guesses sent together must not all read the count before any of them raises it, \
         or the limit holds only for a guesser patient enough to wait"
    );
}

pub async fn a_new_code_starts_its_attempts_afresh<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a code issued to an account
    let account = AccountId::generate(clock::at(1_000));
    secrets
        .issue(
            &account,
            CodePurpose::ConfirmAddress,
            &super::a_pending_code("004217", 1_900),
        )
        .await
        .expect("issuing should succeed");
    // and: attempted up to the limit
    for _ in 0..2 {
        let _counted = secrets
            .attempt(&account, CodePurpose::ConfirmAddress, 2)
            .await;
    }

    // when: a new code is issued
    secrets
        .issue(
            &account,
            CodePurpose::ConfirmAddress,
            &super::a_pending_code("731905", 2_900),
        )
        .await
        .expect("issuing again should succeed");

    // then: an attempt at it is counted as the first
    assert_eq!(
        secrets
            .attempt(&account, CodePurpose::ConfirmAddress, 2)
            .await
            .expect("attempting should succeed"),
        Attempt::Counted(PendingVerification {
            tried: 1,
            ..super::a_pending_code("731905", 2_900)
        }),
        "a new code replaces the old one, and the guesses at the old one no longer count"
    );
}

pub async fn each_account_has_a_code_of_its_own<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a code issued to each of two accounts
    let ada = AccountId::generate(clock::at(1_000));
    let bea = AccountId::generate(clock::at(2_000));
    secrets
        .issue(
            &ada,
            CodePurpose::ConfirmAddress,
            &super::a_pending_code("111111", 1_900),
        )
        .await
        .expect("issuing should succeed");
    secrets
        .issue(
            &bea,
            CodePurpose::ConfirmAddress,
            &super::a_pending_code("222222", 2_900),
        )
        .await
        .expect("issuing should succeed");

    // when: one account's code is attempted and closed
    let _counted = secrets.attempt(&ada, CodePurpose::ConfirmAddress, 5).await;
    secrets
        .close(&ada, CodePurpose::ConfirmAddress, "111111")
        .await
        .expect("closing should succeed");

    // then: the other's is untouched
    assert_eq!(
        secrets
            .attempt(&bea, CodePurpose::ConfirmAddress, 5)
            .await
            .expect("attempting should succeed"),
        Attempt::Counted(PendingVerification {
            tried: 1,
            ..super::a_pending_code("222222", 2_900)
        })
    );
}

pub async fn attempting_or_closing_where_nothing_was_issued_is_harmless<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an account with no code
    let account = AccountId::generate(clock::at(1_000));

    // then: attempting finds nothing
    assert_eq!(
        secrets
            .attempt(&account, CodePurpose::ConfirmAddress, 5)
            .await
            .expect("attempting should succeed"),
        Attempt::Nothing
    );
    // and: closing closes nothing
    assert!(
        !secrets
            .close(&account, CodePurpose::ConfirmAddress, "123456")
            .await
            .expect("closing nothing is fine"),
        "nothing was there to close"
    );
}

pub async fn a_code_is_closed_only_by_itself_and_only_once<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an issued code
    let account = AccountId::generate(clock::at(1_000));
    secrets
        .issue(
            &account,
            CodePurpose::ResetPassword,
            &super::a_pending_code("314159", 1_900),
        )
        .await
        .expect("issuing should succeed");

    // when: it is closed by another code, by itself and by itself again
    let by_another = secrets
        .close(&account, CodePurpose::ResetPassword, "271828")
        .await
        .expect("closing should succeed");
    let by_itself = secrets
        .close(&account, CodePurpose::ResetPassword, "314159")
        .await
        .expect("closing should succeed");
    let again = secrets
        .close(&account, CodePurpose::ResetPassword, "314159")
        .await
        .expect("closing should succeed");

    // then: only the first close by itself closes it
    assert_eq!(
        (by_another, by_itself, again),
        (false, true, false),
        "a code closes only as the code it is, and a second use finds it gone"
    );
}

pub async fn a_code_for_one_purpose_is_no_code_for_another<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a code issued for each of two purposes
    let account = AccountId::generate(clock::at(1_000));
    secrets
        .issue(
            &account,
            CodePurpose::ConfirmAddress,
            &super::a_pending_code("111111", 1_900),
        )
        .await
        .expect("issuing should succeed");
    secrets
        .issue(
            &account,
            CodePurpose::ResetPassword,
            &super::a_pending_code("222222", 2_900),
        )
        .await
        .expect("issuing should succeed");

    // when: the one for confirming the address is closed
    secrets
        .close(&account, CodePurpose::ConfirmAddress, "111111")
        .await
        .expect("closing should succeed");

    // then: none is left for confirming the address
    assert_eq!(
        secrets
            .attempt(&account, CodePurpose::ConfirmAddress, 5)
            .await
            .expect("attempting should succeed"),
        Attempt::Nothing
    );
    // and: the one for resetting the password still counts its attempts
    assert_eq!(
        secrets
            .attempt(&account, CodePurpose::ResetPassword, 5)
            .await
            .expect("attempting should succeed"),
        Attempt::Counted(PendingVerification {
            tried: 1,
            ..super::a_pending_code("222222", 2_900)
        }),
        "a code sent to reset a password must not confirm an address, nor fall with it"
    );
}
