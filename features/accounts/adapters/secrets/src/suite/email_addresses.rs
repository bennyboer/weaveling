use accounts_core::{AccountId, EmailAddress, SecretsError};
use futures_util::future;
use time::OffsetDateTime;
use transactions::Tried;

use super::{Committing, Secrets};

impl<S: Secrets> Committing<'_, S> {
    pub async fn claim(
        &self,
        email: &EmailAddress,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .claim(transaction, email, account, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn take_over(
        &self,
        email: &EmailAddress,
        from: &AccountId,
        to: &AccountId,
        claimed_before: OffsetDateTime,
        at: OffsetDateTime,
    ) -> Result<bool, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let taken = self
                .store
                .take_over(transaction, email, from, to, claimed_before, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(taken)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn release(
        &self,
        email: &EmailAddress,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .release(transaction, email, account)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }
}

pub async fn a_transaction_reads_the_holder_it_claimed_for_before_it_commits<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an address claimed in a transaction not yet finished
    let account = AccountId::generate(clock::at(1_000));
    let mut transaction = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .claim(
            &mut transaction,
            &super::an_address("ada@example.com"),
            &account,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");

    // when: the same transaction asks who holds it, and another address
    let held = secrets
        .store
        .holder(
            Some(&mut transaction),
            &super::an_address("ada@example.com"),
        )
        .await
        .expect("reading should succeed");
    let unheld = secrets
        .store
        .holder(Some(&mut transaction), &super::an_address("bo@example.com"))
        .await
        .expect("reading should succeed");

    // then: it sees its own claim, as a listener holding the transaction must, and nobody else's
    assert_eq!(held, Some(account));
    assert_eq!(unheld, None);
}

pub async fn a_claimed_address_names_its_holder<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: an address claimed by an account
    let account = AccountId::generate(clock::at(1_000));
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &account,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");

    // then: the address names that account
    assert_eq!(
        secrets
            .holder(None, &super::an_address("ada@example.com"))
            .await
            .expect("reading should succeed"),
        Some(account)
    );
}

pub async fn an_address_never_claimed_names_nobody<S: Secrets>(secrets: &Committing<'_, S>) {
    // expect: an address never claimed names nobody
    assert_eq!(
        secrets
            .holder(None, &super::an_address("nobody@example.com"))
            .await
            .expect("reading should succeed"),
        None
    );
}

pub async fn an_address_is_held_by_one_account_only<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: an address claimed by an account
    let first = AccountId::generate(clock::at(1_000));
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &first,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");

    // when: another account claims it
    let second = secrets
        .claim(
            &super::an_address("ada@example.com"),
            &AccountId::generate(clock::at(2_000)),
            clock::at(1_000),
        )
        .await;

    // then: the claim is refused
    assert!(matches!(second, Err(SecretsError::Taken)), "{second:?}");
    // and: the first account still holds it
    assert_eq!(
        secrets
            .holder(None, &super::an_address("ada@example.com"))
            .await
            .expect("reading should succeed"),
        Some(first),
        "two people racing for one address must not both get it, nor the second take it over"
    );
}

pub async fn one_account_may_hold_two_addresses<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: an account
    let account = AccountId::generate(clock::at(1_000));
    // when: it claims two addresses
    for address in ["ada@example.com", "ada@example.org"] {
        secrets
            .claim(&super::an_address(address), &account, clock::at(1_000))
            .await
            .expect("claiming should succeed");
    }

    // then: it holds both
    for address in ["ada@example.com", "ada@example.org"] {
        assert_eq!(
            secrets
                .holder(None, &super::an_address(address))
                .await
                .expect("reading should succeed"),
            Some(account),
            "changing an address holds the new one before the old one is let go"
        );
    }
}

pub async fn a_released_address_can_be_claimed_again<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: an address claimed by an account
    let first = AccountId::generate(clock::at(1_000));
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &first,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");

    // when: the account releases it
    secrets
        .release(&super::an_address("ada@example.com"), &first)
        .await
        .expect("releasing should succeed");
    // then: nobody holds it
    assert_eq!(
        secrets
            .holder(None, &super::an_address("ada@example.com"))
            .await
            .expect("reading should succeed"),
        None
    );

    // and: another account may claim it
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &AccountId::generate(clock::at(2_000)),
            clock::at(1_000),
        )
        .await
        .expect("a released address is free again");
}

pub async fn an_address_is_released_only_by_the_account_holding_it<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an address claimed by an account
    let holder = AccountId::generate(clock::at(1_000));
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &holder,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");

    // when: another account releases it
    secrets
        .release(
            &super::an_address("ada@example.com"),
            &AccountId::generate(clock::at(2_000)),
        )
        .await
        .expect("releasing what is not held is harmless");

    // then: the first account still holds it
    assert_eq!(
        secrets
            .holder(None, &super::an_address("ada@example.com"))
            .await
            .expect("reading should succeed"),
        Some(holder),
        "a sign-up undoing itself must never free an address someone else holds"
    );
}

pub async fn a_claim_made_before_the_moment_given_is_taken_over_from_its_holder<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an address claimed by an account
    let abandoned = AccountId::generate(clock::at(1_000));
    let taking = AccountId::generate(clock::at(3_000));
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &abandoned,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");

    // then: it is taken over as claimed before the moment given
    assert!(
        secrets
            .take_over(
                &super::an_address("ada@example.com"),
                &abandoned,
                &taking,
                clock::at(2_000),
                clock::at(3_000)
            )
            .await
            .expect("taking over should succeed")
    );
    // and: the one taking it over holds it
    assert_eq!(
        secrets
            .holder(None, &super::an_address("ada@example.com"))
            .await
            .expect("reading should succeed"),
        Some(taking)
    );
}

pub async fn a_claim_made_since_the_moment_given_is_kept<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: an address claimed by an account
    let recent = AccountId::generate(clock::at(1_000));
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &recent,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");

    // then: it is not taken over as claimed before a moment no later than its claim
    for claimed_before in [clock::at(1_000), clock::at(500)] {
        assert!(
            !secrets
                .take_over(
                    &super::an_address("ada@example.com"),
                    &recent,
                    &AccountId::generate(clock::at(3_000)),
                    claimed_before,
                    clock::at(3_000),
                )
                .await
                .expect("taking over should succeed"),
            "a sign-up may still be under way"
        );
    }
    // and: its holder still holds it
    assert_eq!(
        secrets
            .holder(None, &super::an_address("ada@example.com"))
            .await
            .expect("reading should succeed"),
        Some(recent)
    );
}

pub async fn a_claim_is_taken_over_only_from_the_holder_named<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an address claimed by an account
    let holder = AccountId::generate(clock::at(1_000));
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &holder,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");

    // then: it is not taken over from another account
    assert!(
        !secrets
            .take_over(
                &super::an_address("ada@example.com"),
                &AccountId::generate(clock::at(1_500)),
                &AccountId::generate(clock::at(3_000)),
                clock::at(2_000),
                clock::at(3_000),
            )
            .await
            .expect("taking over should succeed")
    );
    // and: an address nobody claimed is not taken over
    assert!(
        !secrets
            .take_over(
                &super::an_address("nobody@example.com"),
                &holder,
                &AccountId::generate(clock::at(3_000)),
                clock::at(2_000),
                clock::at(3_000),
            )
            .await
            .expect("an address nobody claimed is not taken over"),
    );
    // and: the holder still holds it
    assert_eq!(
        secrets
            .holder(None, &super::an_address("ada@example.com"))
            .await
            .expect("reading should succeed"),
        Some(holder)
    );
}

pub async fn a_claim_taken_over_is_new_from_then<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: an address taken over
    let abandoned = AccountId::generate(clock::at(1_000));
    let taking = AccountId::generate(clock::at(3_000));
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &abandoned,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");
    secrets
        .take_over(
            &super::an_address("ada@example.com"),
            &abandoned,
            &taking,
            clock::at(2_000),
            clock::at(3_000),
        )
        .await
        .expect("taking over should succeed");

    // then: it is not taken over again as claimed before it was taken over
    assert!(
        !secrets
            .take_over(
                &super::an_address("ada@example.com"),
                &taking,
                &AccountId::generate(clock::at(4_000)),
                clock::at(2_500),
                clock::at(4_000),
            )
            .await
            .expect("taking over should succeed"),
        "the one that took it over is under way from the moment it did"
    );
}

pub async fn a_claim_taken_over_by_many_at_once_goes_to_one<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an address claimed by an account
    let abandoned = AccountId::generate(clock::at(1_000));
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &abandoned,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");
    // and: many who would take it over
    let takers: Vec<AccountId> = (0..8)
        .map(|n| AccountId::generate(clock::at(3_000 + n)))
        .collect();
    let address = super::an_address("ada@example.com");

    // when: they take it over at once
    let taken = future::join_all(takers.iter().map(|taker| {
        secrets.take_over(
            &address,
            &abandoned,
            taker,
            clock::at(2_000),
            clock::at(3_000),
        )
    }))
    .await;

    // then: one of them gets it
    assert_eq!(
        taken
            .into_iter()
            .map(|taken| taken.expect("taking over should succeed"))
            .filter(|took| *took)
            .count(),
        1
    );
}

pub async fn an_address_claimed_or_taken_over_in_a_dropped_transaction_is_held_as_before<
    S: Secrets,
>(
    secrets: &Committing<'_, S>,
) {
    // given: an address claimed in a transaction that is dropped
    let (ada, bob) = (
        AccountId::generate(clock::at(1_000)),
        AccountId::generate(clock::at(1_001)),
    );
    let mut claiming = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .claim(
            &mut claiming,
            &super::an_address("ada@example.com"),
            &ada,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");
    drop(claiming);
    let unclaimed = secrets
        .holder(None, &super::an_address("ada@example.com"))
        .await
        .expect("reading should succeed");
    // and: claimed for good
    secrets
        .claim(
            &super::an_address("ada@example.com"),
            &ada,
            clock::at(1_000),
        )
        .await
        .expect("claiming should succeed");
    // and: taken over in another transaction
    let mut taking_over = secrets.begun().await.expect("beginning should succeed");
    let taken = secrets
        .store
        .take_over(
            &mut taking_over,
            &super::an_address("ada@example.com"),
            &ada,
            &bob,
            clock::at(2_000),
            clock::at(2_000),
        )
        .await
        .expect("taking over should succeed");

    // when: that transaction is dropped
    drop(taking_over);

    // then: the dropped claim held nothing
    assert_eq!(unclaimed, None);
    // and: the take over went through inside its transaction
    assert!(taken);
    // and: the address is held as before
    assert_eq!(
        secrets
            .holder(None, &super::an_address("ada@example.com"))
            .await
            .expect("reading should succeed"),
        Some(ada),
        "a take-over rolled back leaves the claim with whoever held it"
    );
}
