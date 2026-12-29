use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use accounts_core::{
    AccountId, AccountStores, AccountsCore, ProjectParts, SecretStores, SecretsError, Session,
    SessionToken, Sessions, SignedIn, TokenDigest,
};
use accounts_secrets::InMemorySecrets;
use async_trait::async_trait;
use socket_ends::SessionEnd;
use speech::Language;
use time::OffsetDateTime;
use tokio::task::JoinHandle;
use transactions::{InMemoryTransactions, Transaction};

use crate::wiring;
use crate::wiring::{ADA, HER_PASSWORD, Wired};

const SETTLING: Duration = Duration::from_millis(50);
const SOON: Duration = Duration::from_secs(1);
const QUIET: Duration = Duration::from_millis(150);

async fn ada_signed_in(wired: &Wired) -> (SessionToken, SessionEnd) {
    wired
        .accounts
        .sign_up(ADA, "Ada", HER_PASSWORD, Language::English)
        .await
        .expect("signing up should succeed");
    wired
        .accounts
        .verify(ADA, &wired.last_code_sent_to(ADA))
        .await
        .expect("the code sent should verify");

    a_session(wired).await
}

async fn ada_signed_in_until(wired: &Wired) -> (SessionToken, SignedIn) {
    ada_signed_in(wired).await;

    wired
        .accounts
        .begin_session(ADA, HER_PASSWORD)
        .await
        .expect("she signs in")
}

async fn a_session(wired: &Wired) -> (SessionToken, SessionEnd) {
    let (token, signed_in) = wired
        .accounts
        .begin_session(ADA, HER_PASSWORD)
        .await
        .expect("she signs in");
    let end = wired.accounts.session_end(&token, signed_in.session.until);

    (token, end)
}

pub(crate) async fn awaited(end: SessionEnd) -> JoinHandle<()> {
    let waiting = tokio::spawn(async move { end.reached().await });
    tokio::time::sleep(SETTLING).await;

    waiting
}

pub(crate) async fn reached(waiting: JoinHandle<()>) -> bool {
    tokio::time::timeout(SOON, waiting).await.is_ok()
}

pub(crate) async fn still_running(waiting: &mut JoinHandle<()>) -> bool {
    tokio::time::timeout(QUIET, waiting).await.is_err()
}

#[tokio::test]
async fn signing_out_reaches_the_end_of_the_session_at_once() {
    // given: a session
    let wired = wiring::a_workbench();
    let (token, end) = ada_signed_in(&wired).await;
    // and: its end awaited
    let waiting = awaited(end).await;

    // when: she signs out
    wired
        .accounts
        .end_session(&token)
        .await
        .expect("signing out should succeed");

    // then: the end is reached
    assert!(reached(waiting).await);
}

#[tokio::test]
async fn signing_out_elsewhere_leaves_this_session_running() {
    // given: a session
    let wired = wiring::a_workbench();
    let (_, end) = ada_signed_in(&wired).await;
    // and: another one of hers elsewhere
    let (elsewhere, _) = a_session(&wired).await;
    // and: the first one's end awaited
    let mut waiting = awaited(end).await;

    // when: she signs out elsewhere
    wired
        .accounts
        .end_session(&elsewhere)
        .await
        .expect("signing out should succeed");

    // then: this session runs on
    assert!(
        still_running(&mut waiting).await,
        "asked again, this session still counts"
    );
}

#[tokio::test]
async fn the_end_of_a_session_is_reached_at_its_last_moment() {
    // given: a session with its last moment soon
    let wired = wiring::a_workbench();
    let (token, signed_in) = ada_signed_in_until(&wired).await;
    wired
        .clock
        .set(signed_in.session.until - time::Duration::milliseconds(300));
    // and: its end awaited
    let mut waiting = awaited(wired.accounts.session_end(&token, signed_in.session.until)).await;

    // then: the end is not reached before its last moment
    assert!(
        still_running(&mut waiting).await,
        "not before its last moment"
    );
    // and: it is reached at it
    assert!(reached(waiting).await);
}

#[tokio::test]
async fn a_session_used_meanwhile_runs_past_the_last_moment_it_had() {
    // given: a session with its last moment soon
    let wired = wiring::a_workbench();
    let (token, signed_in) = ada_signed_in_until(&wired).await;
    wired
        .clock
        .set(signed_in.session.until - time::Duration::milliseconds(300));
    // and: its end awaited
    let mut waiting = awaited(wired.accounts.session_end(&token, signed_in.session.until)).await;

    // when: it is used elsewhere meanwhile
    wired
        .accounts
        .signed_in(&token)
        .await
        .expect("asking should succeed")
        .expect("she is still signed in");

    // then: its end is not reached at the last moment it had
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        still_running(&mut waiting).await,
        "a stream open is not cut off while the session was used elsewhere"
    );
}

#[tokio::test]
async fn a_session_already_over_is_ended_from_the_start() {
    // given: a session signed out of
    let wired = wiring::a_workbench();
    let (token, end) = ada_signed_in(&wired).await;
    wired
        .accounts
        .end_session(&token)
        .await
        .expect("signing out should succeed");

    // then: its end is reached as soon as it is awaited
    assert!(reached(tokio::spawn(async move { end.reached().await })).await);
}

struct Unreachable {
    kept: Arc<InMemorySecrets>,
    down: AtomicBool,
}

#[async_trait]
impl Sessions for Unreachable {
    async fn open(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        session: &Session,
    ) -> Result<(), SecretsError> {
        self.kept.open(transaction, digest, session).await
    }

    async fn find(&self, digest: &TokenDigest) -> Result<Option<Session>, SecretsError> {
        if self.down.load(Ordering::SeqCst) {
            return Err(SecretsError::Backend(
                "the sessions cannot be reached".into(),
            ));
        }

        self.kept.find(digest).await
    }

    async fn extend(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        until: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        self.kept.extend(transaction, digest, until).await
    }

    async fn end(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<(), SecretsError> {
        self.kept.end(transaction, digest).await
    }
    async fn end_every_session_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        self.kept.end_every_session_of(transaction, account).await
    }

    async fn keep_newest_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        owing: bool,
        keep: usize,
    ) -> Result<(), SecretsError> {
        self.kept
            .keep_newest_of(transaction, account, owing, keep)
            .await
    }

    async fn forget_sessions_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        self.kept
            .forget_sessions_run_out_before(before, at_most)
            .await
    }
}

#[tokio::test]
async fn a_session_that_cannot_be_asked_about_is_not_taken_for_ended() {
    // given: sessions that can go out of reach
    let wired = wiring::a_workbench();
    ada_signed_in(&wired).await;
    let sessions = Arc::new(Unreachable {
        kept: wired.secrets.clone(),
        down: AtomicBool::new(false),
    });
    let accounts = AccountsCore::new(
        AccountStores {
            store: wired.store.clone(),
            transactions: Arc::new(InMemoryTransactions::new()),
            secrets: SecretStores {
                sessions: sessions.clone(),
                ..SecretStores::kept_by(wired.secrets.clone(), wired.throttles.clone())
            },
            catalog: wired.catalog.clone(),
            trash: wired.trash.clone(),
            projects: ProjectParts::of(wired.projects.clone()),
            tombstones: Arc::new(wired.tombstones.clone()),
        },
        wired.mailbox.clone(),
        wired.clock.clone(),
    );
    // and: a session with its end awaited
    let (token, signed_in) = accounts
        .begin_session(ADA, HER_PASSWORD)
        .await
        .expect("she signs in");
    // and: another one of hers elsewhere
    let (elsewhere, _) = accounts
        .begin_session(ADA, HER_PASSWORD)
        .await
        .expect("she signs in elsewhere");
    let mut waiting = awaited(accounts.session_end(&token, signed_in.session.until)).await;

    // when: the sessions go out of reach as she signs out elsewhere
    sessions.down.store(true, Ordering::SeqCst);
    accounts
        .end_session(&elsewhere)
        .await
        .expect("signing out should succeed");

    // then: this session runs on
    assert!(
        still_running(&mut waiting).await,
        "a store out of reach for a moment signs nobody out"
    );
}

#[tokio::test]
async fn signing_in_once_more_than_sessions_may_be_kept_ends_the_oldest() {
    // given: ada signed in, and signed in again a second apart as often as an account keeps sessions
    let wired = wiring::a_workbench();
    let (oldest, _) = ada_signed_in(&wired).await;
    let mut newest = None;
    for each in 1..=accounts_core::SESSIONS_PER_ACCOUNT.most() {
        wired
            .clock
            .set(clock::at(1_700_000_000) + time::Duration::seconds(each as i64));
        newest = Some(a_session(&wired).await.0);
    }
    let newest = newest.expect("she signed in again");

    // when: each session is asked about
    let oldest_signed_in = wired
        .accounts
        .signed_in(&oldest)
        .await
        .expect("asking should succeed");
    let newest_signed_in = wired
        .accounts
        .signed_in(&newest)
        .await
        .expect("asking should succeed");

    // then: the oldest is ended
    assert!(oldest_signed_in.is_none());
    // and: the newest runs
    assert!(newest_signed_in.is_some());
}
