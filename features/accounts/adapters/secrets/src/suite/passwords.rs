use accounts_core::{AccountId, PasswordHash, SecretsError};
use transactions::Tried;

use super::{Committing, Secrets};

impl<S: Secrets> Committing<'_, S> {
    pub async fn keep(
        &self,
        account: &AccountId,
        password: &PasswordHash,
    ) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .keep(transaction, account, password)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }
}

pub async fn a_kept_password_is_read_back_until_a_new_one_replaces_it<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an account
    let account = AccountId::generate(clock::at(1_000));
    // when: a password is kept for it
    secrets
        .keep(&account, &super::a_hash("$argon2id$first"))
        .await
        .expect("keeping should succeed");
    // then: it is read back
    assert_eq!(
        secrets.of(&account).await.expect("reading should succeed"),
        Some(super::a_hash("$argon2id$first"))
    );

    // when: a new one is kept
    secrets
        .keep(&account, &super::a_hash("$argon2id$second"))
        .await
        .expect("keeping again should succeed");
    // then: only the new one is read back
    assert_eq!(
        secrets.of(&account).await.expect("reading should succeed"),
        Some(super::a_hash("$argon2id$second")),
        "only the latest password is kept, so a leaked table holds no old one"
    );
}

pub async fn each_account_has_a_password_of_its_own_or_none<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a password kept for one account
    let ada = AccountId::generate(clock::at(1_000));
    secrets
        .keep(&ada, &super::a_hash("$argon2id$ada"))
        .await
        .expect("keeping should succeed");

    // then: another account has none
    assert_eq!(
        secrets
            .of(&AccountId::generate(clock::at(2_000)))
            .await
            .expect("reading should succeed"),
        None,
        "an account may sign in without a password one day, by a key or elsewhere"
    );
}

pub async fn a_first_password_kept_in_a_dropped_transaction_was_never_kept<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a first password kept in a transaction
    let ada = AccountId::generate(clock::at(1_000));
    let mut keeping = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .keep(&mut keeping, &ada, &super::a_hash("$argon2id$first"))
        .await
        .expect("keeping should succeed");

    // when: the transaction is dropped
    drop(keeping);

    // then: the account has no password
    assert_eq!(
        secrets.of(&ada).await.expect("reading should succeed"),
        None
    );
}
