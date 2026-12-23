use accounts_core::{
    AccountError, AccountId, AccountsCore, AccountsError, EmailAddress, EmailAddresses,
    KeyCeremonies, KeyCredentials, KeyId, KeyRole, SealingKey, SecondFactors, SecondStepWay,
    SessionToken, Stage,
};
use eventsourcing::ServiceError;
use serde_json::{Value, json};
use speech::Language;
use time::Duration;
use webauthn_authenticator_rs::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;
use webauthn_rs::prelude::{CreationChallengeResponse, RequestChallengeResponse, Url};

use crate::wiring;
use crate::wiring::{ADA, HER_PASSWORD, Wired};

const SERVED_AT: &str = "https://weaveling.example.com";
const GRACE: &str = "grace@example.com";

struct Bench {
    wired: Wired,
    accounts: AccountsCore,
}

async fn signed_up(wired: &Wired, email: &str) -> AccountId {
    wired
        .accounts
        .sign_up(email, "Someone", HER_PASSWORD, Language::English)
        .await
        .expect("signing up should succeed");
    wired
        .accounts
        .verify(email, &wired.last_code_sent_to(email))
        .await
        .expect("the code sent should verify");

    wired
        .secrets
        .holder(None, &EmailAddress::new(email).expect("a plain address"))
        .await
        .expect("reading should succeed")
        .expect("the address should be held")
}

fn bench() -> Bench {
    let wired = wiring::a_workbench();
    let accounts = wired
        .accounts
        .clone()
        .holding_key_ceremonies(KeyCeremonies::serving_at(SERVED_AT).expect("a public URL"));

    Bench { wired, accounts }
}

fn made_by(authenticator: &mut SoftPasskey, asked: Value) -> Value {
    let asked: CreationChallengeResponse =
        serde_json::from_value(asked).expect("the browser is asked in the WebAuthn shape");
    let made = authenticator
        .do_registration(Url::parse(SERVED_AT).expect("a URL"), asked)
        .expect("the authenticator makes a key");

    serde_json::to_value(made).expect("the answer is plain data")
}

/// The software passkey stores no credential on itself, so a passkey's options are relaxed for it.
/// The server asks for a resident key, but never checks that it got one.
fn not_resident(mut asked: Value) -> Value {
    asked["publicKey"]["authenticatorSelection"]["residentKey"] = "discouraged".into();
    asked["publicKey"]["authenticatorSelection"]["requireResidentKey"] = false.into();

    asked
}

fn touch_of(authenticator: &mut SoftPasskey, asked: Value) -> Value {
    let asked: RequestChallengeResponse =
        serde_json::from_value(asked).expect("the browser is asked in the WebAuthn shape");
    let touched = authenticator
        .do_authentication(Url::parse(SERVED_AT).expect("a URL"), asked)
        .expect("the authenticator signs the challenge");

    serde_json::to_value(touched).expect("the answer is plain data")
}

impl Bench {
    async fn session_of(&self, email: &str) -> SessionToken {
        self.accounts
            .begin_session(email, HER_PASSWORD)
            .await
            .expect("signing in should succeed")
            .0
    }

    async fn answered(&self, account: &AccountId) -> Value {
        self.answered_by(&mut SoftPasskey::new(true), account).await
    }

    async fn answered_by(&self, authenticator: &mut SoftPasskey, account: &AccountId) -> Value {
        let asked = self
            .accounts
            .begin_adding_key(account, KeyRole::SecondFactor, None, HER_PASSWORD)
            .await
            .expect("adding begins");

        made_by(authenticator, asked)
    }

    async fn touched_by(&self, authenticator: &mut SoftPasskey, owing: &SessionToken) -> Value {
        let asked = self
            .accounts
            .begin_answering_with_key(owing)
            .await
            .expect("answering begins");

        touch_of(authenticator, asked)
    }

    async fn added(
        &self,
        account: &AccountId,
        name: &str,
        session: &SessionToken,
    ) -> accounts_core::AddedKey {
        let answer = self.answered(account).await;

        self.accounts
            .finish_adding_key(account, name, &answer, session)
            .await
            .expect("the key is added")
    }

    async fn is_open(&self, session: &SessionToken) -> bool {
        self.accounts
            .signed_in(session)
            .await
            .expect("reading should succeed")
            .is_some()
    }
}

fn refused_for(error: AccountsError) -> Option<AccountError> {
    match error {
        AccountsError::Events(ServiceError::Refused(refused)) => Some(refused),
        _ => None,
    }
}

#[tokio::test]
async fn a_key_is_added_for_the_second_step_under_its_name_with_ten_recovery_codes() {
    // given: a signed-in account without a second factor
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let elsewhere = bench.session_of(ADA).await;
    assert!(bench.is_open(&elsewhere).await);
    bench
        .wired
        .clock
        .set(clock::at(1_700_000_000) + Duration::seconds(1));

    // when: a key the authenticator made is added
    let added = bench.added(&ada, "YubiKey blue", &session).await;

    // then: the account holds it, named, answering the second step
    let account = bench
        .wired
        .account(&ada)
        .await
        .expect("the account should exist")
        .state;
    let held = &account.keys()[&added.key];
    assert_eq!(held.name.as_str(), "YubiKey blue");
    assert_eq!(held.role, KeyRole::SecondFactor);
    assert!(account.second_factor().is_some());
    // and: its credential is kept
    assert_eq!(
        bench
            .wired
            .secrets
            .credentials_of(&ada)
            .await
            .expect("reading should succeed")
            .iter()
            .map(|(key, _)| *key)
            .collect::<Vec<_>>(),
        vec![added.key]
    );
    // and: ten recovery codes come with it, as the first second factor
    assert_eq!(added.recovery_codes.map(|codes| codes.len()), Some(10));
    // and: the session goes on as a new one, every other one ended
    assert!(bench.is_open(&added.session).await);
    assert!(!bench.is_open(&session).await);
    assert!(!bench.is_open(&elsewhere).await);
}

#[tokio::test]
async fn a_key_beside_a_second_factor_brings_no_new_codes() {
    // given: an account with a key answering its second step
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let first = bench.added(&ada, "YubiKey blue", &session).await;
    let codes_before = bench
        .wired
        .secrets
        .recovery_codes_of(&ada)
        .await
        .expect("reading should succeed");

    // when: another key is added
    let second = bench.added(&ada, "YubiKey green", &first.session).await;

    // then: no codes come with it, and the ones kept are the first key's still
    assert!(second.recovery_codes.is_none());
    assert_eq!(
        bench
            .wired
            .secrets
            .recovery_codes_of(&ada)
            .await
            .expect("reading should succeed"),
        codes_before
    );
    // and: the account holds both
    assert_eq!(
        bench
            .wired
            .account(&ada)
            .await
            .expect("the account should exist")
            .state
            .keys()
            .len(),
        2
    );
}

#[tokio::test]
async fn an_answer_with_nothing_under_way_adds_no_key() {
    // given: a signed-in account
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let answer = bench.answered(&ada).await;
    bench
        .accounts
        .finish_adding_key(&ada, "YubiKey blue", &answer, &session)
        .await
        .expect("the key is added");
    let session = bench.session_of(ADA).await;

    // when: the same answer is given once more
    let again = bench
        .accounts
        .finish_adding_key(&ada, "YubiKey green", &answer, &session)
        .await;

    // then: it is refused, nothing being under way
    assert!(
        matches!(again, Err(AccountsError::NoKeyBeingAdded)),
        "{again:?}"
    );
    // when: an adding is begun and answered five minutes later
    let late = bench.answered(&ada).await;
    bench
        .wired
        .clock
        .set(clock::at(1_700_000_000) + Duration::minutes(5));
    let after = bench
        .accounts
        .finish_adding_key(&ada, "YubiKey green", &late, &session)
        .await;
    // then: it is refused as well
    assert!(
        matches!(after, Err(AccountsError::NoKeyBeingAdded)),
        "{after:?}"
    );
}

#[tokio::test]
async fn an_answer_to_another_accounts_adding_makes_no_key() {
    // given: two accounts adding a key at once
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let grace = signed_up(&bench.wired, GRACE).await;
    let session = bench.session_of(ADA).await;
    let _hers = bench
        .accounts
        .begin_adding_key(&ada, KeyRole::SecondFactor, None, HER_PASSWORD)
        .await
        .expect("adding begins");
    let theirs = bench.answered(&grace).await;

    // when: the second account's answer is given for the first
    let crossed = bench
        .accounts
        .finish_adding_key(&ada, "YubiKey blue", &theirs, &session)
        .await;

    // then: no key is made
    assert!(
        matches!(crossed, Err(AccountsError::KeyRefused)),
        "{crossed:?}"
    );
    // and: nor is one by an answer that is none
    let _again = bench.answered(&ada).await;
    let nonsense = bench
        .accounts
        .finish_adding_key(&ada, "YubiKey blue", &json!({ "id": "nonsense" }), &session)
        .await;
    assert!(
        matches!(nonsense, Err(AccountsError::KeyRefused)),
        "{nonsense:?}"
    );
}

#[tokio::test]
async fn a_name_another_key_has_is_refused_without_spending_the_adding() {
    // given: an account holding a key, adding another
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let first = bench.added(&ada, "YubiKey blue", &session).await;
    let answer = bench.answered(&ada).await;

    // when: the new key is given the first one's name
    let taken = bench
        .accounts
        .finish_adding_key(&ada, "YubiKey blue", &answer, &first.session)
        .await
        .map(|_| ())
        .map_err(refused_for);

    // then: it is refused
    assert_eq!(taken, Err(Some(AccountError::KeyNameTaken)));
    // and: the same answer still adds it under another name
    bench
        .accounts
        .finish_adding_key(&ada, "YubiKey green", &answer, &first.session)
        .await
        .expect("the adding is still under way");
}

#[tokio::test]
async fn without_a_public_url_no_key_is_added() {
    // given: an instance not told where it is served
    let wired = wiring::a_workbench();
    let ada = signed_up(&wired, ADA).await;

    // when: adding a key begins
    let begun = wired
        .accounts
        .begin_adding_key(&ada, KeyRole::SecondFactor, None, HER_PASSWORD)
        .await;

    // then: it is refused
    assert!(
        matches!(begun, Err(AccountsError::KeysUnavailable)),
        "{begun:?}"
    );
}

#[tokio::test]
async fn a_key_is_renamed_to_a_name_no_other_key_of_the_account_has() {
    // given: an account holding two keys
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let blue = bench.added(&ada, "YubiKey blue", &session).await;
    let green = bench.added(&ada, "YubiKey green", &blue.session).await;

    // when: one is renamed to a free name
    bench
        .accounts
        .rename_key(&ada, &blue.key, "Keyring")
        .await
        .expect("a free name");

    // then: it holds the new name
    let account = bench
        .wired
        .account(&ada)
        .await
        .expect("the account should exist")
        .state;
    assert_eq!(account.keys()[&blue.key].name.as_str(), "Keyring");
    // and: renaming one to the other's name is refused
    let taken = bench
        .accounts
        .rename_key(&ada, &green.key, "Keyring")
        .await
        .map_err(refused_for);
    assert_eq!(taken, Err(Some(AccountError::KeyNameTaken)));
    // and: a blank name is refused
    let blank = bench.accounts.rename_key(&ada, &green.key, "  ").await;
    assert!(
        matches!(blank, Err(AccountsError::InvalidKeyName(_))),
        "{blank:?}"
    );
}

#[tokio::test]
async fn a_key_is_removed_for_the_password_ending_every_other_session() {
    // given: an account holding a key, signed in twice
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let added = bench.added(&ada, "YubiKey blue", &session).await;
    let elsewhere = bench.session_of(ADA).await;
    assert!(bench.is_open(&elsewhere).await);
    bench
        .wired
        .clock
        .set(clock::at(1_700_000_000) + Duration::seconds(1));

    // when: removing it is asked with a wrong password
    let wrong = bench
        .accounts
        .remove_key(&ada, &added.key, "not her password", &added.session)
        .await;

    // then: it is refused, and the key stays
    assert!(
        matches!(wrong, Err(AccountsError::PasswordWrong)),
        "{wrong:?}"
    );
    // when: it is asked with her password
    let renewed = bench
        .accounts
        .remove_key(&ada, &added.key, HER_PASSWORD, &added.session)
        .await
        .expect("her password removes it");
    // then: the key and its credential are gone, and so is the second step
    let account = bench
        .wired
        .account(&ada)
        .await
        .expect("the account should exist")
        .state;
    assert!(account.keys().is_empty());
    assert!(account.second_factor().is_none());
    assert!(
        bench
            .wired
            .secrets
            .credentials_of(&ada)
            .await
            .expect("reading should succeed")
            .is_empty()
    );
    // and: the session goes on as a new one
    assert!(bench.is_open(&renewed).await);
    assert!(!bench.is_open(&added.session).await);
    assert!(!bench.is_open(&elsewhere).await);
    // and: removing it again is refused, the key being gone
    let again = bench
        .accounts
        .remove_key(&ada, &added.key, HER_PASSWORD, &renewed)
        .await;
    assert!(matches!(again, Err(AccountsError::NoSuchKey)), "{again:?}");
}

#[tokio::test]
async fn guessing_the_password_to_remove_a_key_is_throttled() {
    // given: a signed-in account
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let key = KeyId::generate(clock::at(1_700_000_000));

    // when: five wrong passwords are given
    for _ in 0..5 {
        let wrong = bench
            .accounts
            .remove_key(&ada, &key, "a guess", &session)
            .await;
        assert!(
            matches!(wrong, Err(AccountsError::PasswordWrong)),
            "{wrong:?}"
        );
    }

    // then: the next try has to wait, even with her password
    let waiting = bench
        .accounts
        .remove_key(&ada, &key, HER_PASSWORD, &session)
        .await;
    assert!(
        matches!(waiting, Err(AccountsError::Throttled { .. })),
        "{waiting:?}"
    );
}

async fn with_a_key(bench: &Bench, email: &str) -> (AccountId, SoftPasskey) {
    let account = signed_up(&bench.wired, email).await;
    let session = bench.session_of(email).await;
    let mut authenticator = SoftPasskey::new(true);
    let answer = bench.answered_by(&mut authenticator, &account).await;
    bench
        .accounts
        .finish_adding_key(&account, "YubiKey blue", &answer, &session)
        .await
        .expect("the key is added");

    (account, authenticator)
}

#[tokio::test]
async fn a_session_owing_its_second_factor_is_signed_in_by_a_touch_of_the_key() {
    // given: an account with a key, signing in anew and owing its second factor
    let bench = bench();
    let (ada, mut authenticator) = with_a_key(&bench, ADA).await;
    let owing = bench.session_of(ADA).await;
    let before = bench
        .wired
        .secrets
        .credentials_of(&ada)
        .await
        .expect("reading should succeed");

    // when: the key is touched to answer it
    let touch = bench.touched_by(&mut authenticator, &owing).await;
    let (signed_in, account) = bench
        .accounts
        .answer_with_key(&owing, &touch)
        .await
        .expect("the touch answers the second step");

    // then: a session signed in all the way opens, in place of the owing one
    assert_eq!(account.session.stage, Stage::SignedIn);
    assert!(bench.is_open(&signed_in).await);
    assert!(!bench.is_open(&owing).await);
    // and: the key's credential is written anew, its counter moved on
    let after = bench
        .wired
        .secrets
        .credentials_of(&ada)
        .await
        .expect("reading should succeed");
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].0, before[0].0);
    assert_ne!(after[0].1.written, before[0].1.written);
}

#[tokio::test]
async fn a_touch_answers_once() {
    // given: a session owing its second factor, answered by a touch
    let bench = bench();
    let (_, mut authenticator) = with_a_key(&bench, ADA).await;
    let owing = bench.session_of(ADA).await;
    let touch = bench.touched_by(&mut authenticator, &owing).await;
    let other_owing = bench.session_of(ADA).await;
    bench
        .accounts
        .answer_with_key(&owing, &touch)
        .await
        .expect("the touch answers the second step");

    // when: the same touch is given again, for another session owing
    let again = bench.accounts.answer_with_key(&other_owing, &touch).await;

    // then: it is refused, nothing being asked of that session
    assert!(
        matches!(again, Err(AccountsError::NoKeyBeingAsked)),
        "{again:?}"
    );
}

#[tokio::test]
async fn a_touch_given_for_another_accounts_asking_answers_nothing() {
    // given: two accounts with keys, both owing their second factor
    let bench = bench();
    let (_, _) = with_a_key(&bench, ADA).await;
    let (_, mut theirs) = with_a_key(&bench, GRACE).await;
    let hers = bench.session_of(ADA).await;
    let their_owing = bench.session_of(GRACE).await;
    bench
        .accounts
        .begin_answering_with_key(&hers)
        .await
        .expect("answering begins");

    // when: the second account's touch is given for the first
    let touch = bench.touched_by(&mut theirs, &their_owing).await;
    let crossed = bench.accounts.answer_with_key(&hers, &touch).await;

    // then: it is refused
    assert!(
        matches!(crossed, Err(AccountsError::KeyRefused)),
        "{crossed:?}"
    );
}

#[tokio::test]
async fn asking_again_for_the_same_account_replaces_what_was_asked_before() {
    // given: Ada owing her second factor, asked for a touch
    let bench = bench();
    let (_, mut authenticator) = with_a_key(&bench, ADA).await;
    let hers = bench.session_of(ADA).await;
    let asked = bench
        .accounts
        .begin_answering_with_key(&hers)
        .await
        .expect("answering begins");
    // and: another session of hers, signed in too and asking
    let theirs = bench.session_of(ADA).await;
    let asked_again = bench
        .accounts
        .begin_answering_with_key(&theirs)
        .await
        .expect("answering begins");

    // when: she touches her key for what she was asked first
    let answered = bench
        .accounts
        .answer_with_key(&hers, &touch_of(&mut authenticator, asked))
        .await;

    // then: nothing is asked of her session any more
    assert!(
        matches!(answered, Err(AccountsError::NoKeyBeingAsked)),
        "an account holds one ask at a time, so it cannot crowd out the asks of others:          {answered:?}"
    );
    // and: the later ask is still answered, by the session that made it
    bench
        .accounts
        .answer_with_key(&theirs, &touch_of(&mut authenticator, asked_again))
        .await
        .expect("a session's touch for another's ask leaves that ask standing");
}

#[tokio::test]
async fn one_account_asking_again_and_again_crowds_out_no_other_accounts_touch() {
    // given: Ada owing her second factor, asked for a touch
    let bench = bench();
    let (_, mut hers_to_touch) = with_a_key(&bench, ADA).await;
    let hers = bench.session_of(ADA).await;
    let asked = bench
        .accounts
        .begin_answering_with_key(&hers)
        .await
        .expect("answering begins");
    // and: someone with a key of their own, owing their second factor
    with_a_key(&bench, GRACE).await;
    let theirs = bench.session_of(GRACE).await;

    // when: they ask for a touch more times than the instance holds asks at once
    for _ in 0..1_001 {
        bench
            .accounts
            .begin_answering_with_key(&theirs)
            .await
            .expect("answering begins");
    }
    // and: Ada touches her key for what she was asked
    let answered = bench
        .accounts
        .answer_with_key(&hers, &touch_of(&mut hers_to_touch, asked))
        .await;

    // then: it answers her second step
    assert!(
        answered.is_ok(),
        "each ask replaces the account's last one, so asking again pushes out nobody else's:          {answered:?}"
    );
}

#[tokio::test]
async fn codes_guessed_wrong_by_another_session_keep_no_key_from_answering() {
    // given: Ada with TOTP and a key, owing her second factor
    let bench = with_totp_too(bench());
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let session = totp_set_up(&bench, &ada, &session).await;
    let mut authenticator = SoftPasskey::new(true);
    let answer = bench.answered_by(&mut authenticator, &ada).await;
    bench
        .accounts
        .finish_adding_key(&ada, "YubiKey blue", &answer, &session)
        .await
        .expect("the key is added");
    let hers = bench.session_of(ADA).await;
    // and: someone who knows her password guessing codes until held back
    let theirs = bench.session_of(ADA).await;
    let mut guessed = Ok(());
    for _ in 0..6 {
        guessed = bench
            .accounts
            .answer_with_totp(&theirs, "000000")
            .await
            .map(|_| ());
    }
    assert!(
        matches!(guessed, Err(AccountsError::Throttled { .. })),
        "{guessed:?}"
    );

    // when: she touches her key
    let touch = bench.touched_by(&mut authenticator, &hers).await;
    let answered = bench.accounts.answer_with_key(&hers, &touch).await;

    // then: it answers her second step
    assert!(
        answered.is_ok(),
        "a touch cannot be guessed, so codes guessed wrong do not hold it back: {answered:?}"
    );
}

#[tokio::test]
async fn a_session_owing_nothing_is_not_asked_for_a_key() {
    // given: an account without a second factor, signed in all the way
    let bench = bench();
    signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;

    // when: answering with a key is begun for that session
    let begun = bench.accounts.begin_answering_with_key(&session).await;

    // then: it is refused, nothing being owed
    assert!(
        matches!(begun, Err(AccountsError::NoSecondFactorOwed)),
        "{begun:?}"
    );
}

fn with_totp_too(bench: Bench) -> Bench {
    Bench {
        accounts: bench.accounts.sealing_totp_secrets(
            accounts_core::TotpKey::from_hex(crate::totp_bench::KEY).expect("a test key"),
        ),
        wired: bench.wired,
    }
}

async fn totp_set_up(bench: &Bench, account: &AccountId, session: &SessionToken) -> SessionToken {
    totp_set_up_with_secret(bench, account, session).await.0
}

async fn totp_set_up_with_secret(
    bench: &Bench,
    account: &AccountId,
    session: &SessionToken,
) -> (SessionToken, String) {
    let setting_up = bench
        .accounts
        .begin_setting_up_totp(account, HER_PASSWORD)
        .await
        .expect("setting up begins");
    let code = crate::totp_bench::code_of(&setting_up.secret, 1_700_000_000);
    let session = bench
        .accounts
        .finish_setting_up_totp(account, &code, session)
        .await
        .expect("the code finishes setting up")
        .0;

    (session, setting_up.secret)
}

async fn codes_kept(bench: &Bench, account: &AccountId) -> usize {
    bench
        .wired
        .secrets
        .recovery_codes_of(account)
        .await
        .expect("reading should succeed")
        .len()
}

#[tokio::test]
async fn turning_totp_off_beside_a_key_keeps_the_recovery_codes() {
    // given: an account with TOTP and a key answering its second step
    let bench = with_totp_too(bench());
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let session = totp_set_up(&bench, &ada, &session).await;
    let added = bench.added(&ada, "YubiKey blue", &session).await;

    // when: TOTP is turned off for her password
    bench
        .accounts
        .turn_off_totp(&ada, HER_PASSWORD, &added.session)
        .await
        .expect("her password turns it off");

    // then: the recovery codes stay, the key still answering the second step
    assert_eq!(codes_kept(&bench, &ada).await, 10);
    let account = bench
        .wired
        .account(&ada)
        .await
        .expect("the account should exist")
        .state;
    assert_eq!(
        account
            .second_factor()
            .map(|factor| factor.recovery_codes_left),
        Some(10)
    );
}

#[tokio::test]
async fn removing_a_key_keeps_the_codes_while_totp_answers_and_forgets_them_with_the_last() {
    // given: an account with TOTP and a key answering its second step
    let bench = with_totp_too(bench());
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let session = totp_set_up(&bench, &ada, &session).await;
    let added = bench.added(&ada, "YubiKey blue", &session).await;

    // when: the key is removed
    let session = bench
        .accounts
        .remove_key(&ada, &added.key, HER_PASSWORD, &added.session)
        .await
        .expect("her password removes it");

    // then: the codes stay, TOTP still answering
    assert_eq!(codes_kept(&bench, &ada).await, 10);
    // when: TOTP is turned off as well
    bench
        .accounts
        .turn_off_totp(&ada, HER_PASSWORD, &session)
        .await
        .expect("her password turns it off");
    // then: the codes are forgotten with the last second factor
    assert_eq!(codes_kept(&bench, &ada).await, 0);
}

#[tokio::test]
async fn new_recovery_codes_are_drawn_for_the_password_where_only_a_key_answers() {
    // given: an account whose second step only a key answers
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    bench.added(&ada, "YubiKey blue", &session).await;
    let before = bench
        .wired
        .secrets
        .recovery_codes_of(&ada)
        .await
        .expect("reading should succeed");

    // when: new codes are drawn with a wrong password
    let wrong = bench
        .accounts
        .draw_recovery_codes(&ada, "not her password")
        .await;

    // then: it is refused
    assert!(
        matches!(wrong, Err(AccountsError::PasswordWrong)),
        "{wrong:?}"
    );
    // when: they are drawn with her password
    let drawn = bench
        .accounts
        .draw_recovery_codes(&ada, HER_PASSWORD)
        .await
        .expect("her password draws them");
    // then: ten new codes replace the old
    assert_eq!(drawn.len(), 10);
    assert_ne!(
        bench
            .wired
            .secrets
            .recovery_codes_of(&ada)
            .await
            .expect("reading should succeed"),
        before
    );
}

#[tokio::test]
async fn the_way_that_answered_last_is_asked_first_next_time() {
    // given: an account with TOTP and a key
    let bench = with_totp_too(bench());
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let (session, secret) = totp_set_up_with_secret(&bench, &ada, &session).await;
    let mut authenticator = SoftPasskey::new(true);
    let answer = bench.answered_by(&mut authenticator, &ada).await;
    bench
        .accounts
        .finish_adding_key(&ada, "YubiKey blue", &answer, &session)
        .await
        .expect("the key is added");
    let asked_way = async || {
        let account = bench
            .wired
            .account(&ada)
            .await
            .expect("the account should exist")
            .state;
        bench
            .accounts
            .asked_way(&ada, &account)
            .await
            .expect("reading should succeed")
    };

    // expect: a key is asked first, nothing having answered yet
    assert_eq!(asked_way().await, Some(SecondStepWay::Key));
    // when: a sign-in's second step is answered by the app
    bench
        .wired
        .clock
        .set(clock::at(1_700_000_000) + Duration::seconds(30));
    let owing = bench.session_of(ADA).await;
    bench
        .accounts
        .answer_with_totp(&owing, &crate::totp_bench::code_of(&secret, 1_700_000_030))
        .await
        .expect("the app's code answers");
    // then: the app is asked first next time
    assert_eq!(asked_way().await, Some(SecondStepWay::Totp));
    // when: the next one is answered by the key
    let owing = bench.session_of(ADA).await;
    let touch = bench.touched_by(&mut authenticator, &owing).await;
    bench
        .accounts
        .answer_with_key(&owing, &touch)
        .await
        .expect("the touch answers");
    // then: the key is asked first again
    assert_eq!(asked_way().await, Some(SecondStepWay::Key));
}

#[tokio::test]
async fn a_passkey_is_added_to_sign_in_alone_bringing_no_second_step() {
    // given: a signed-in account without a second factor
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;

    // when: a passkey the authenticator made is added
    let asked = bench
        .accounts
        .begin_adding_key(&ada, KeyRole::Primary, None, HER_PASSWORD)
        .await
        .expect("adding begins");
    let answer = made_by(&mut SoftPasskey::new(true), not_resident(asked));
    let added = bench
        .accounts
        .finish_adding_key(&ada, "MacBook", &answer, &session)
        .await
        .expect("the passkey is added");

    // then: the account holds it as signing in alone
    let account = bench
        .wired
        .account(&ada)
        .await
        .expect("the account should exist")
        .state;
    assert_eq!(account.keys()[&added.key].role, KeyRole::Primary);
    // and: it brings no second step, nor recovery codes
    assert!(account.second_factor().is_none());
    assert!(added.recovery_codes.is_none());
    assert_eq!(codes_kept(&bench, &ada).await, 0);
}

async fn with_a_passkey(bench: &Bench, email: &str) -> (AccountId, SoftPasskey) {
    let account = signed_up(&bench.wired, email).await;
    let session = bench.session_of(email).await;
    let mut authenticator = SoftPasskey::new(true);
    let asked = bench
        .accounts
        .begin_adding_key(&account, KeyRole::Primary, None, HER_PASSWORD)
        .await
        .expect("adding begins");
    let answer = made_by(&mut authenticator, not_resident(asked));
    bench
        .accounts
        .finish_adding_key(&account, "MacBook", &answer, &session)
        .await
        .expect("the passkey is added");

    (account, authenticator)
}

/// The software passkey stores no credential.
/// So the account's credentials are passed to it, and the user handle is added to its answer.
/// This is what a passkey stored on a device does on its own: it finds the credentials and answers with the user handle.
async fn passkey_touch(
    bench: &Bench,
    authenticator: &mut SoftPasskey,
    account: &AccountId,
) -> (accounts_core::SigningIn, Value) {
    passkey_touch_begun_on(&bench.accounts, bench, authenticator, account).await
}

/// A touch of the passkey, the sign-in begun on the instance given.
async fn passkey_touch_begun_on(
    instance: &AccountsCore,
    bench: &Bench,
    authenticator: &mut SoftPasskey,
    account: &AccountId,
) -> (accounts_core::SigningIn, Value) {
    let (signing_in, mut asked) = instance
        .begin_signing_in_with_passkey()
        .expect("signing in begins");
    let held: Vec<Value> = bench
        .wired
        .secrets
        .credentials_of(account)
        .await
        .expect("reading should succeed")
        .into_iter()
        .map(|(_, credential)| {
            let written: Value =
                serde_json::from_str(&credential.written).expect("a credential is JSON");
            json!({ "type": "public-key", "id": written["cred_id"] })
        })
        .collect();
    asked["publicKey"]["allowCredentials"] = held.into();
    let mut touch = touch_of(authenticator, asked);
    touch["response"]["userHandle"] = base64_url(account.as_uuid().as_bytes()).into();

    (signing_in, touch)
}

/// Encodes bytes as base64url without padding.
/// The tests use it for the user handle a passkey answers with, which is the account's id.
pub(crate) fn base64_url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    bytes
        .chunks(3)
        .flat_map(|chunk| {
            let joined = chunk.iter().enumerate().fold(0_u32, |joined, (at, byte)| {
                joined | u32::from(*byte) << (16 - 8 * at)
            });
            (0..=chunk.len())
                .map(move |at| ALPHABET[(joined >> (18 - 6 * at) & 63) as usize] as char)
        })
        .collect()
}

#[tokio::test]
async fn a_passkey_signs_in_alone_owing_no_second_step() {
    // given: an account with a passkey and a second-step key, nobody signed in
    let bench = bench();
    let (ada, mut authenticator) = with_a_passkey(&bench, ADA).await;
    let session = bench.session_of(ADA).await;
    bench.added(&ada, "YubiKey blue", &session).await;

    // when: the passkey is touched to sign in, no address typed
    let (signing_in, touch) = passkey_touch(&bench, &mut authenticator, &ada).await;
    let (token, signed_in) = bench
        .accounts
        .sign_in_with_passkey(&signing_in, &touch)
        .await
        .expect("the passkey signs in");

    // then: she is signed in all the way, owing no second step though she has one
    assert_eq!(signed_in.session.account, ada);
    assert_eq!(signed_in.session.stage, Stage::SignedIn);
    assert!(bench.is_open(&token).await);
    // and: the same touch signs in nobody again
    let again = bench
        .accounts
        .sign_in_with_passkey(&signing_in, &touch)
        .await;
    assert!(
        matches!(again, Err(AccountsError::NoKeyBeingAsked)),
        "{again:?}"
    );
}

#[tokio::test]
async fn sign_ins_begun_by_the_thousand_crowd_out_none() {
    // given: an account with a passkey, its touch to sign in begun
    let bench = bench();
    let (ada, mut authenticator) = with_a_passkey(&bench, ADA).await;
    let (signing_in, touch) = passkey_touch(&bench, &mut authenticator, &ada).await;

    // when: anybody begins a great many sign-ins meanwhile
    for _ in 0..2_000 {
        bench
            .accounts
            .begin_signing_in_with_passkey()
            .expect("signing in begins");
    }

    // then: hers still signs her in
    let signed_in = bench
        .accounts
        .sign_in_with_passkey(&signing_in, &touch)
        .await;
    assert!(
        signed_in.is_ok(),
        "what a sign-in asked is held by the browser, so no number of others crowds it out:          {signed_in:?}"
    );
}

#[tokio::test]
async fn a_sign_in_brought_back_late_or_altered_signs_in_nobody() {
    // given: an account with a passkey, two touches to sign in begun
    let bench = bench();
    let (ada, mut authenticator) = with_a_passkey(&bench, ADA).await;
    let (signing_in, touch) = passkey_touch(&bench, &mut authenticator, &ada).await;
    let (other, other_touch) = passkey_touch(&bench, &mut authenticator, &ada).await;

    // when: the one is brought back altered
    let mut altered = signing_in.as_str().to_owned();
    let last = if altered.ends_with('0') { "1" } else { "0" };
    altered.replace_range(altered.len() - 1.., last);
    let tampered = bench
        .accounts
        .sign_in_with_passkey(&accounts_core::SigningIn::told(&altered), &touch)
        .await;

    // then: nothing is found under way
    assert!(
        matches!(tampered, Err(AccountsError::NoKeyBeingAsked)),
        "{tampered:?}"
    );

    // when: the other is brought back five minutes later
    bench
        .wired
        .clock
        .set(clock::at(1_700_000_000) + Duration::minutes(5));
    let late = bench
        .accounts
        .sign_in_with_passkey(&other, &other_touch)
        .await;

    // then: it has run out
    assert!(
        matches!(late, Err(AccountsError::NoKeyBeingAsked)),
        "{late:?}"
    );
}

#[tokio::test]
async fn a_key_for_the_second_step_signs_in_nobody_alone() {
    // given: an account whose only key answers the second step
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let mut authenticator = SoftPasskey::new(true);
    let answer = bench.answered_by(&mut authenticator, &ada).await;
    bench
        .accounts
        .finish_adding_key(&ada, "YubiKey blue", &answer, &session)
        .await
        .expect("the key is added");

    // when: it is touched to sign in alone
    let (signing_in, touch) = passkey_touch(&bench, &mut authenticator, &ada).await;
    let refused = bench
        .accounts
        .sign_in_with_passkey(&signing_in, &touch)
        .await;

    // then: it is refused
    assert!(
        matches!(refused, Err(AccountsError::KeyRefused)),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_locked_account_is_not_signed_in_by_its_passkey() {
    // given: an account with a passkey, locked by an operator
    let bench = bench();
    let (ada, mut authenticator) = with_a_passkey(&bench, ADA).await;
    let grace = signed_up(&bench.wired, GRACE).await;
    let code = bench
        .accounts
        .draw_operator_code()
        .await
        .expect("drawing should succeed")
        .expect("nobody operates yet");
    bench
        .accounts
        .become_operator(&grace, code.as_str())
        .await
        .expect("the code drawn makes an operator");
    bench
        .accounts
        .lock(&grace, &ada, "Sent spam.", None)
        .await
        .expect("the operator locks her");

    // when: its passkey is touched to sign in
    let (signing_in, touch) = passkey_touch(&bench, &mut authenticator, &ada).await;
    let refused = bench
        .accounts
        .sign_in_with_passkey(&signing_in, &touch)
        .await;

    // then: it is refused as locked
    assert!(matches!(refused, Err(AccountsError::Locked)), "{refused:?}");
}

#[tokio::test]
async fn a_passkey_demoted_for_the_password_answers_the_second_step_with_recovery_codes() {
    // given: an account whose only key is a passkey
    let bench = bench();
    let (ada, _) = with_a_passkey(&bench, ADA).await;
    let session = bench.session_of(ADA).await;
    let key = *bench
        .wired
        .account(&ada)
        .await
        .expect("the account should exist")
        .state
        .keys()
        .keys()
        .next()
        .expect("her passkey");

    // when: demoting it is asked with a wrong password
    let wrong = bench
        .accounts
        .demote_key(&ada, &key, "not her password", &session)
        .await;

    // then: it is refused
    assert!(
        matches!(wrong, Err(AccountsError::PasswordWrong)),
        "{wrong:?}"
    );
    // when: it is asked with her password
    let demoted = bench
        .accounts
        .demote_key(&ada, &key, HER_PASSWORD, &session)
        .await
        .expect("her password demotes it");
    // then: it answers the second step, the first second factor, with ten recovery codes kept
    let account = bench
        .wired
        .account(&ada)
        .await
        .expect("the account should exist")
        .state;
    assert_eq!(account.keys()[&key].role, KeyRole::SecondFactor);
    assert_eq!(demoted.recovery_codes.map(|codes| codes.len()), Some(10));
    assert_eq!(codes_kept(&bench, &ada).await, 10);
    assert!(bench.is_open(&demoted.session).await);
}

#[tokio::test]
async fn a_second_step_key_is_promoted_by_a_passkey_made_in_its_place_and_its_second_step_ends() {
    // given: an account whose only second factor is a key, its codes kept
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let mut authenticator = SoftPasskey::new(true);
    let first = bench.answered_by(&mut authenticator, &ada).await;
    let added = bench
        .accounts
        .finish_adding_key(&ada, "YubiKey blue", &first, &session)
        .await
        .expect("the key is added");
    let old_credential = bench
        .wired
        .secrets
        .credentials_of(&ada)
        .await
        .expect("reading should succeed")[0]
        .1
        .id
        .clone();

    // when: a passkey is made in its place, the old key not excluded
    let asked = bench
        .accounts
        .begin_adding_key(&ada, KeyRole::Primary, Some(&added.key), HER_PASSWORD)
        .await
        .expect("adding begins");
    assert_eq!(
        asked["publicKey"]["excludeCredentials"]
            .as_array()
            .map(Vec::len),
        Some(0),
        "the key replaced may be made anew on the same device"
    );
    let answer = made_by(&mut authenticator, not_resident(asked));
    let promoted = bench
        .accounts
        .replace_key_by_passkey(&ada, &added.key, &answer, HER_PASSWORD, &added.session)
        .await
        .expect("her password promotes it");

    // then: the passkey holds the old key's name, signing in alone, and the old key is gone
    let account = bench
        .wired
        .account(&ada)
        .await
        .expect("the account should exist")
        .state;
    assert_eq!(account.keys().len(), 1);
    let held = &account.keys()[&promoted.key];
    assert_eq!(held.name.as_str(), "YubiKey blue");
    assert_eq!(held.role, KeyRole::Primary);
    let credentials = bench
        .wired
        .secrets
        .credentials_of(&ada)
        .await
        .expect("reading should succeed");
    assert_eq!(credentials.len(), 1);
    assert_ne!(credentials[0].1.id, old_credential);
    // and: the second step ended, its recovery codes with it
    assert!(account.second_factor().is_none());
    assert_eq!(codes_kept(&bench, &ada).await, 0);
    assert!(bench.is_open(&promoted.session).await);
}

#[tokio::test]
async fn a_key_promoted_beside_totp_keeps_the_recovery_codes() {
    // given: an account with TOTP and a second-step key
    let bench = with_totp_too(bench());
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let session = totp_set_up(&bench, &ada, &session).await;
    let added = bench.added(&ada, "YubiKey blue", &session).await;

    // when: the key is promoted
    let asked = bench
        .accounts
        .begin_adding_key(&ada, KeyRole::Primary, Some(&added.key), HER_PASSWORD)
        .await
        .expect("adding begins");
    let answer = made_by(&mut SoftPasskey::new(true), not_resident(asked));
    bench
        .accounts
        .replace_key_by_passkey(&ada, &added.key, &answer, HER_PASSWORD, &added.session)
        .await
        .expect("her password promotes it");

    // then: TOTP still answers the second step, its codes kept
    assert_eq!(codes_kept(&bench, &ada).await, 10);
}

const SEALING_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

/// Another instance serving the same accounts, from the same stores.
/// It seals sign-ins by passkey with the key given, or with one it draws itself.
fn another_instance(bench: &Bench, sealing_key: Option<&str>) -> AccountsCore {
    let ceremonies = KeyCeremonies::serving_at(SERVED_AT).expect("a public URL");
    let ceremonies = match sealing_key {
        Some(key) => {
            ceremonies.sealing_sign_ins_with(SealingKey::from_hex(key).expect("a sealing key"))
        }
        None => ceremonies,
    };

    bench
        .wired
        .accounts
        .clone()
        .holding_key_ceremonies(ceremonies)
}

#[tokio::test]
async fn a_key_whose_adding_began_on_one_instance_is_added_on_another() {
    // given: Ada adding a key on one instance
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let answer = bench.answered(&ada).await;

    // when: the browser's answer reaches another instance
    let added = another_instance(&bench, None)
        .finish_adding_key(&ada, "YubiKey blue", &answer, &session)
        .await;

    // then: the key is added there
    assert!(added.is_ok(), "{:?}", added.err());
}

#[tokio::test]
async fn a_touch_asked_for_on_one_instance_answers_the_second_step_on_another() {
    // given: Ada with a key for the second step, owing it after her password
    let bench = bench();
    let ada = signed_up(&bench.wired, ADA).await;
    let session = bench.session_of(ADA).await;
    let mut authenticator = SoftPasskey::new(true);
    let answer = bench.answered_by(&mut authenticator, &ada).await;
    bench
        .accounts
        .finish_adding_key(&ada, "YubiKey blue", &answer, &session)
        .await
        .expect("the key is added");
    let owing = bench.session_of(ADA).await;
    let touch = bench.touched_by(&mut authenticator, &owing).await;

    // when: the touch reaches another instance
    let answered = another_instance(&bench, None)
        .answer_with_key(&owing, &touch)
        .await;

    // then: she is signed in all the way there
    let (_, signed_in) = answered.expect("the touch answers the second step");
    assert_eq!(signed_in.session.stage, Stage::SignedIn);
}

#[tokio::test]
async fn a_passkey_sign_in_begun_on_one_instance_is_finished_on_another_sharing_its_sealing_key() {
    // given: Ada with a passkey, and two instances sealing with the same key
    let bench = bench();
    let (ada, mut authenticator) = with_a_passkey(&bench, ADA).await;
    let one = another_instance(&bench, Some(SEALING_KEY));
    let other = another_instance(&bench, Some(SEALING_KEY));

    // when: the sign-in begins on one and the touch reaches the other
    let (signing_in, touch) = passkey_touch_begun_on(&one, &bench, &mut authenticator, &ada).await;
    let signed_in = other.sign_in_with_passkey(&signing_in, &touch).await;

    // then: she is signed in
    assert!(signed_in.is_ok(), "{:?}", signed_in.err());
    // and: the same touch signs in nobody on the first instance
    let again = one.sign_in_with_passkey(&signing_in, &touch).await;
    assert!(
        matches!(again, Err(AccountsError::NoKeyBeingAsked)),
        "{again:?}"
    );
}

#[tokio::test]
async fn a_passkey_sign_in_is_not_finished_on_an_instance_sealing_with_a_key_of_its_own() {
    // given: Ada with a passkey, and two instances each drawing a key of their own
    let bench = bench();
    let (ada, mut authenticator) = with_a_passkey(&bench, ADA).await;
    let one = another_instance(&bench, None);
    let other = another_instance(&bench, None);

    // when: the sign-in begins on one and the touch reaches the other
    let (signing_in, touch) = passkey_touch_begun_on(&one, &bench, &mut authenticator, &ada).await;
    let refused = other.sign_in_with_passkey(&signing_in, &touch).await;

    // then: nothing is under way there
    assert!(
        matches!(refused, Err(AccountsError::NoKeyBeingAsked)),
        "{refused:?}"
    );
}
