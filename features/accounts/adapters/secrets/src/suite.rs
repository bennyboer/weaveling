use accounts_core::{
    AccountId, Attempt, CodeDigest, CodePurpose, Dismissal, EmailAddress, EmailAddresses,
    InvitationTickets, KeyCeremoniesUnderWay, KeyCredentials, Operators, PasswordHash, Passwords,
    PendingVerification, SecondFactors, SecretsError, Session, SessionToken, Sessions, Stage,
    TokenDigest, Verifications,
};
use std::ops::Deref;

use transactions::{Transaction, Transactions};

mod email_addresses;
mod forgetting;
mod invitation_tickets;
mod key_ceremonies;
mod key_credentials;
mod operators;
mod passwords;
mod second_factors;
mod sessions;
mod verifications;

pub use email_addresses::*;
pub use forgetting::*;
pub use invitation_tickets::*;
pub use key_ceremonies::*;
pub use key_credentials::*;
pub use operators::*;
pub use passwords::*;
pub use second_factors::*;
pub use sessions::*;
pub use verifications::*;

pub trait Secrets:
    EmailAddresses
    + InvitationTickets
    + Operators
    + Passwords
    + SecondFactors
    + KeyCredentials
    + KeyCeremoniesUnderWay
    + Sessions
    + Verifications
{
}

impl<
    S: EmailAddresses
        + InvitationTickets
        + Operators
        + Passwords
        + SecondFactors
        + KeyCredentials
        + KeyCeremoniesUnderWay
        + Sessions
        + Verifications,
> Secrets for S
{
}

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: Secrets;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Store> {
        Committing {
            store: self.store(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

pub struct Committing<'a, S> {
    store: &'a S,
    transactions: &'a dyn Transactions,
}

impl<S: Secrets> Committing<'_, S> {
    async fn begun(&self) -> Result<Transaction, SecretsError> {
        self.transactions
            .begin()
            .await
            .map_err(SecretsError::backend)
    }
}

impl<S> Deref for Committing<'_, S> {
    type Target = S;

    fn deref(&self) -> &S {
        self.store
    }
}

fn an_address(raw: &str) -> EmailAddress {
    EmailAddress::new(raw).expect("a plain address")
}

fn a_hash(phc: &str) -> PasswordHash {
    PasswordHash::kept(phc.to_owned())
}

fn a_pending_code(code: &str, until: i64) -> PendingVerification {
    PendingVerification {
        digest: CodeDigest::kept(code.to_owned()),
        until: clock::at(until),
        tried: 0,
    }
}

fn a_session(stage: Stage) -> Session {
    Session {
        account: AccountId::generate(clock::at(1_000)),
        stage,
        begun: clock::at(1_699_000_000),
        until: clock::at(1_700_000_000),
    }
}

fn a_digest(of: &str) -> TokenDigest {
    TokenDigest::kept(of.to_owned())
}

async fn an_operator_appointed_at<S: Secrets>(
    secrets: &Committing<'_, S>,
    seconds: i64,
) -> AccountId {
    let account = AccountId::generate(clock::at(seconds));
    secrets
        .appoint(&account)
        .await
        .expect("appointing should succeed");

    account
}

pub async fn an_address_released_or_a_password_kept_in_a_dropped_transaction_is_as_before<
    S: Secrets,
>(
    secrets: &Committing<'_, S>,
) {
    // given: an address claimed and a password kept
    let ada = AccountId::generate(clock::at(1_000));
    secrets
        .claim(&an_address("ada@example.com"), &ada, clock::at(1_000))
        .await
        .expect("claiming should succeed");
    secrets
        .keep(&ada, &a_hash("$argon2id$first"))
        .await
        .expect("keeping should succeed");
    // and: the address released in a transaction that is dropped
    let mut releasing = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .release(&mut releasing, &an_address("ada@example.com"), &ada)
        .await
        .expect("releasing should succeed");
    drop(releasing);
    // and: a new password kept in another transaction
    let mut keeping = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .keep(&mut keeping, &ada, &a_hash("$argon2id$second"))
        .await
        .expect("keeping should succeed");

    // when: that transaction is dropped
    drop(keeping);

    // then: the address is held as before
    assert_eq!(
        secrets
            .holder(None, &an_address("ada@example.com"))
            .await
            .expect("reading should succeed"),
        Some(ada)
    );
    // and: the password is the first
    assert_eq!(
        secrets.of(&ada).await.expect("reading should succeed"),
        Some(a_hash("$argon2id$first"))
    );
}

pub async fn sessions_codes_and_operators_written_in_a_transaction_that_is_dropped_are_gone<
    S: Secrets,
>(
    secrets: &Committing<'_, S>,
) {
    // given: an account with an issued code and an open session, and two operators
    let ada = AccountId::generate(clock::at(1_000));
    let grace = an_operator_appointed_at(secrets, 2_000).await;
    an_operator_appointed_at(secrets, 3_000).await;
    secrets
        .issue(
            &ada,
            CodePurpose::ConfirmAddress,
            &a_pending_code("004217", 1_900),
        )
        .await
        .expect("issuing should succeed");
    let kept_session = SessionToken::drawn().digest();
    secrets
        .open(&kept_session, &a_session(Stage::SignedIn))
        .await
        .expect("opening should succeed");
    // and: in a transaction a session opened, the open one ended, the code attempted and closed, another code issued, the account appointed and an operator dismissed
    let dropped_session = SessionToken::drawn().digest();
    let mut transaction = secrets.begun().await.expect("beginning should succeed");
    let store = secrets.store;
    store
        .open(
            &mut transaction,
            &dropped_session,
            &a_session(Stage::SignedIn),
        )
        .await
        .expect("opening should succeed");
    store
        .end(&mut transaction, &kept_session)
        .await
        .expect("ending should succeed");
    store
        .attempt(&mut transaction, &ada, CodePurpose::ConfirmAddress, 5)
        .await
        .expect("attempting should succeed");
    store
        .issue(
            &mut transaction,
            &ada,
            CodePurpose::ResetPassword,
            &a_pending_code("777777", 1_900),
        )
        .await
        .expect("issuing should succeed");
    store
        .close(
            &mut transaction,
            &ada,
            CodePurpose::ConfirmAddress,
            &CodeDigest::kept("004217".to_owned()),
        )
        .await
        .expect("closing should succeed");
    store
        .appoint(&mut transaction, &ada)
        .await
        .expect("appointing should succeed");
    store
        .dismiss(&mut transaction, &grace)
        .await
        .expect("dismissing should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: the session opened in it is not found
    assert!(
        secrets
            .find(&dropped_session)
            .await
            .expect("finding should succeed")
            .is_none()
    );
    // and: the one ended in it is still open
    assert!(
        secrets
            .find(&kept_session)
            .await
            .expect("finding should succeed")
            .is_some()
    );
    // and: the code is still open and unattempted
    assert_eq!(
        secrets
            .attempt(&ada, CodePurpose::ConfirmAddress, 5)
            .await
            .expect("attempting should succeed"),
        Attempt::Counted(PendingVerification {
            tried: 1,
            ..a_pending_code("004217", 1_900)
        }),
        "the code is still open and the dropped attempt never counted"
    );
    // and: no code issued in it is open
    assert_eq!(
        secrets
            .attempt(&ada, CodePurpose::ResetPassword, 5)
            .await
            .expect("attempting should succeed"),
        Attempt::Nothing
    );
    // and: nobody was appointed or dismissed in it
    assert_eq!(
        (
            secrets
                .dismiss(&ada)
                .await
                .expect("dismissing should succeed"),
            secrets
                .dismiss(&grace)
                .await
                .expect("dismissing should succeed"),
        ),
        (Dismissal::NotAppointed, Dismissal::Dismissed),
        "Ada was never appointed and Grace never dismissed"
    );
}

#[macro_export]
macro_rules! secrets_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::secrets_conformance_case!(
            $workbench,
            sessions_codes_and_operators_written_in_a_transaction_that_is_dropped_are_gone
        );
        $crate::secrets_conformance_case!($workbench, a_kept_ticket_is_taken_once_and_whole);
        $crate::secrets_conformance_case!($workbench, no_code_is_kept_once_someone_is_an_operator);
        $crate::secrets_conformance_case!(
            $workbench,
            a_code_kept_before_someone_became_an_operator_is_taken_no_more
        );
        $crate::secrets_conformance_case!($workbench, an_operator_is_appointed_until_dismissed);
        $crate::secrets_conformance_case!(
            $workbench,
            a_code_kept_or_taken_in_a_transaction_that_is_dropped_is_as_it_was
        );
        $crate::secrets_conformance_case!(
            $workbench,
            an_address_claimed_or_taken_over_in_a_dropped_transaction_is_held_as_before
        );
        $crate::secrets_conformance_case!(
            $workbench,
            an_address_released_or_a_password_kept_in_a_dropped_transaction_is_as_before
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_first_password_kept_in_a_dropped_transaction_was_never_kept
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_used_ticket_retired_in_a_dropped_transaction_stays_used
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_ticket_kept_in_a_dropped_transaction_was_never_kept
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_ticket_taken_in_a_dropped_transaction_is_still_open
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_ticket_forgotten_or_retired_in_a_dropped_transaction_is_still_there
        );
        $crate::secrets_conformance_case!($workbench, a_digest_nobody_was_given_takes_no_ticket);
        $crate::secrets_conformance_case!(
            $workbench,
            a_ticket_kept_again_is_kept_once_as_it_first_was
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_forgotten_invitation_leaves_no_ticket_and_the_others_kept
        );
        $crate::secrets_conformance_case!($workbench, a_ticket_taken_by_many_at_once_goes_to_one);
        $crate::secrets_conformance_case!(
            $workbench,
            an_invitation_kept_again_by_another_digest_keeps_its_first
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_retired_ticket_is_never_taken_nor_kept_again_and_the_others_stay
        );
        $crate::secrets_conformance_case!(
            $workbench,
            the_tombstones_of_retired_tickets_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::secrets_conformance_case!($workbench, a_ticket_taken_is_not_kept_again);
        $crate::secrets_conformance_case!(
            $workbench,
            a_ticket_into_a_project_is_kept_with_its_project_and_who_issued_it
        );
        $crate::secrets_conformance_case!($workbench, a_found_ticket_is_left_to_be_taken);
        $crate::secrets_conformance_case!(
            $workbench,
            a_ticket_still_open_is_found_by_its_invitation_to_take_it_up_signed_in
        );
        $crate::secrets_conformance_case!($workbench, a_ticket_forgotten_is_not_kept_again);
        $crate::secrets_conformance_case!(
            $workbench,
            an_invitation_forgotten_before_its_ticket_came_keeps_none
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_claim_made_before_the_moment_given_is_taken_over_from_its_holder
        );
        $crate::secrets_conformance_case!($workbench, a_claim_made_since_the_moment_given_is_kept);
        $crate::secrets_conformance_case!(
            $workbench,
            a_claim_is_taken_over_only_from_the_holder_named
        );
        $crate::secrets_conformance_case!($workbench, a_claim_taken_over_is_new_from_then);
        $crate::secrets_conformance_case!(
            $workbench,
            a_claim_taken_over_by_many_at_once_goes_to_one
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_kept_code_is_held_until_taken_and_no_other_is
        );
        $crate::secrets_conformance_case!($workbench, a_kept_code_is_taken_once);
        $crate::secrets_conformance_case!($workbench, only_the_latest_code_kept_can_be_taken);
        $crate::secrets_conformance_case!($workbench, no_code_kept_takes_nothing);
        $crate::secrets_conformance_case!($workbench, a_code_taken_by_many_at_once_goes_to_one);
        $crate::secrets_conformance_case!($workbench, nobody_is_an_operator_until_appointed);
        $crate::secrets_conformance_case!($workbench, appointing_twice_is_appointing_once);
        $crate::secrets_conformance_case!($workbench, one_of_two_operators_is_dismissed);
        $crate::secrets_conformance_case!($workbench, the_last_operator_is_kept);
        $crate::secrets_conformance_case!($workbench, someone_never_appointed_is_not_dismissed);
        $crate::secrets_conformance_case!($workbench, operators_dismissed_all_at_once_leave_one);
        $crate::secrets_conformance_case!($workbench, a_claimed_address_names_its_holder);
        $crate::secrets_conformance_case!(
            $workbench,
            a_transaction_reads_the_holder_it_claimed_for_before_it_commits
        );
        $crate::secrets_conformance_case!($workbench, an_address_never_claimed_names_nobody);
        $crate::secrets_conformance_case!($workbench, an_address_is_held_by_one_account_only);
        $crate::secrets_conformance_case!($workbench, one_account_may_hold_two_addresses);
        $crate::secrets_conformance_case!($workbench, a_released_address_can_be_claimed_again);
        $crate::secrets_conformance_case!(
            $workbench,
            an_address_is_released_only_by_the_account_holding_it
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_kept_password_is_read_back_until_a_new_one_replaces_it
        );
        $crate::secrets_conformance_case!(
            $workbench,
            each_account_has_a_password_of_its_own_or_none
        );
        $crate::secrets_conformance_case!(
            $workbench,
            each_attempt_at_an_issued_code_is_counted_until_it_is_closed
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_code_is_closed_only_by_itself_and_only_once
        );
        $crate::secrets_conformance_case!(
            $workbench,
            attempts_beyond_the_limit_are_not_counted_but_exhausted
        );
        $crate::secrets_conformance_case!($workbench, attempts_made_at_once_are_counted_one_by_one);
        $crate::secrets_conformance_case!($workbench, a_new_code_starts_its_attempts_afresh);
        $crate::secrets_conformance_case!($workbench, each_account_has_a_code_of_its_own);
        $crate::secrets_conformance_case!(
            $workbench,
            attempting_or_closing_where_nothing_was_issued_is_harmless
        );
        $crate::secrets_conformance_case!(
            $workbench,
            an_opened_session_is_found_by_its_tokens_digest_until_it_ends
        );
        $crate::secrets_conformance_case!(
            $workbench,
            an_account_keeping_its_newest_sessions_ends_the_older_ones_and_no_one_elses
        );
        $crate::secrets_conformance_case!(
            $workbench,
            sessions_owing_a_second_factor_are_kept_apart_from_the_others
        );
        $crate::secrets_conformance_case!($workbench, a_token_nobody_was_given_finds_nothing);
        $crate::secrets_conformance_case!($workbench, each_stage_is_kept_as_it_was);
        $crate::secrets_conformance_case!($workbench, ending_one_session_leaves_the_others_open);
        $crate::secrets_conformance_case!(
            $workbench,
            a_session_extended_runs_out_later_and_never_earlier
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_code_for_one_purpose_is_no_code_for_another
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_totp_being_set_up_is_in_use_only_once_finished
        );
        $crate::secrets_conformance_case!(
            $workbench,
            only_the_latest_setup_is_finished_and_only_once
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_totp_set_up_anew_stays_in_use_until_the_new_one_is_finished
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_step_is_accepted_only_after_the_last_accepted
        );
        $crate::secrets_conformance_case!($workbench, a_step_accepted_by_many_at_once_goes_to_one);
        $crate::secrets_conformance_case!($workbench, no_step_is_accepted_without_a_totp_in_use);
        $crate::secrets_conformance_case!($workbench, recovery_codes_kept_replace_the_ones_before);
        $crate::secrets_conformance_case!($workbench, a_recovery_code_is_used_once);
        $crate::secrets_conformance_case!(
            $workbench,
            a_recovery_code_used_by_many_at_once_goes_to_one
        );
        $crate::secrets_conformance_case!(
            $workbench,
            forgetting_a_totp_takes_its_setup_along_and_leaves_the_codes
        );
        $crate::secrets_conformance_case!(
            $workbench,
            totp_writes_in_a_dropped_transaction_leave_it_as_it_was
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_first_setup_begun_in_a_dropped_transaction_was_never_begun
        );
        $crate::secrets_conformance_case!(
            $workbench,
            an_accounts_credentials_are_its_own_the_oldest_key_first
        );
        $crate::secrets_conformance_case!(
            $workbench,
            no_credential_is_held_by_two_keys_of_any_accounts
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_credential_offered_by_many_at_once_is_kept_once
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_renewed_credential_reads_as_renewed_and_only_where_it_is_held
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_forgotten_credential_is_gone_and_may_be_kept_again
        );
        $crate::secrets_conformance_case!(
            $workbench,
            credential_writes_in_a_dropped_transaction_leave_them_as_they_were
        );
        $crate::secrets_conformance_case!(
            $workbench,
            the_way_that_answered_last_is_noted_for_each_account_in_place_of_the_one_before
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_forgotten_account_holds_no_secret_and_others_keep_theirs
        );
        $crate::secrets_conformance_case!(
            $workbench,
            sessions_and_codes_run_out_are_forgotten_oldest_first_and_the_rest_kept
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_code_held_for_the_first_to_sign_up_with_it_is_taken_by_nobody_else
        );
        $crate::secrets_conformance_case!($workbench, a_code_kept_anew_is_held_for_nobody);
        $crate::secrets_conformance_case!(
            $workbench,
            a_ceremony_held_is_taken_once_with_what_was_asked_and_when
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_ceremony_begun_again_replaces_the_one_before
        );
        $crate::secrets_conformance_case!(
            $workbench,
            each_account_holds_a_ceremony_of_each_kind_of_its_own
        );
        $crate::secrets_conformance_case!(
            $workbench,
            a_ceremony_held_for_one_session_is_taken_by_that_session_alone
        );
        $crate::secrets_conformance_case!($workbench, a_ceremony_taken_by_many_at_once_goes_to_one);
        $crate::secrets_conformance_case!(
            $workbench,
            a_sign_in_by_passkey_counts_once_even_used_by_many_at_once
        );
        $crate::secrets_conformance_case!(
            $workbench,
            ceremonies_and_sign_ins_begun_long_ago_are_forgotten_oldest_first_and_the_rest_kept
        );
    };
}
