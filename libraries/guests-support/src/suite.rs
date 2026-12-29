use eventsourcing::{AccountId, Agent, GuestId};
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::{GuestAccessError, KnownGuestAccess, Subject};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: KnownGuestAccess;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn tombstones(&self) -> &dyn Tombstones;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

fn the_loom() -> Subject {
    Subject::new("reading_copy", "copy_loom")
}

fn the_weft() -> Subject {
    Subject::new("reading_copy", "copy_weft")
}

fn priya() -> Agent {
    Agent::Guest(GuestId::from("guest_priya"))
}

fn marta() -> Agent {
    Agent::Account(AccountId::from("account_marta"))
}

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(seconds).expect("a plausible moment")
}

async fn begun<W: Workbench>(bench: &W) -> Transaction {
    bench
        .transactions()
        .begin()
        .await
        .expect("beginning should succeed")
}

async fn finished(transaction: Transaction) {
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

/// Lets a guest in to a subject, in a transaction of its own, as a listener does.
async fn let_in<W: Workbench>(bench: &W, guest: &Agent, subject: &Subject) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .let_in(&mut transaction, guest, subject, 1, at(100))
        .await
        .expect("letting in should succeed");
    finished(transaction).await;
}

/// Tells that a subject is gone, in a transaction of its own, as a listener does.
async fn gone<W: Workbench>(bench: &W, subject: &Subject, when: i64) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .subject_gone(&mut transaction, subject, at(when))
        .await
        .expect("telling a subject gone should succeed");
    finished(transaction).await;
}

async fn lets_in<W: Workbench>(bench: &W, guest: &Agent, subject: &Subject) -> bool {
    bench
        .store()
        .lets_in(None, guest, subject)
        .await
        .expect("asking should succeed")
}

async fn subjects_of<W: Workbench>(bench: &W, guest: &Agent) -> Vec<Subject> {
    bench
        .store()
        .subjects_of(guest)
        .await
        .expect("asking should succeed")
}

pub async fn nobody_is_let_in_before_it_is_heard<W: Workbench>(bench: &W) {
    // expect: neither a guest nor an account let in anywhere
    for guest in [priya(), marta()] {
        assert!(!lets_in(bench, &guest, &the_loom()).await);
        assert_eq!(subjects_of(bench, &guest).await, Vec::<Subject>::new());
    }
}

pub async fn a_guest_let_in_to_a_subject_sees_it_alone<W: Workbench>(bench: &W) {
    // given: priya, a guest, let in to the loom
    let_in(bench, &priya(), &the_loom()).await;

    // then: she is let in to the loom, and to nothing else
    assert!(lets_in(bench, &priya(), &the_loom()).await);
    assert!(!lets_in(bench, &priya(), &the_weft()).await);
    assert_eq!(subjects_of(bench, &priya()).await, vec![the_loom()]);
    // and: nobody else is let in through her
    assert!(!lets_in(bench, &marta(), &the_loom()).await);
}

pub async fn a_guest_and_an_account_of_the_same_id_are_kept_apart<W: Workbench>(bench: &W) {
    // given: a guest let in to the loom, whose id an account happens to share
    let_in(
        bench,
        &Agent::Guest(GuestId::from("shared_id")),
        &the_loom(),
    )
    .await;

    // then: the account is not let in
    assert!(
        !lets_in(
            bench,
            &Agent::Account(AccountId::from("shared_id")),
            &the_loom()
        )
        .await
    );
}

pub async fn an_account_is_let_in_to_several_subjects_and_letting_it_in_again_changes_nothing<
    W: Workbench,
>(
    bench: &W,
) {
    // given: marta, an account, let in to the weft and the loom, and to the loom again
    for subject in [&the_weft(), &the_loom(), &the_loom()] {
        let_in(bench, &marta(), subject).await;
    }

    // then: she is let in to both, each once, in the order of their names
    assert_eq!(
        subjects_of(bench, &marta()).await,
        vec![the_loom(), the_weft()]
    );
}

pub async fn once_a_subject_is_gone_nobody_is_let_in_and_a_late_letting_in_brings_nobody_back<
    W: Workbench,
>(
    bench: &W,
) {
    // given: priya and marta let in to the loom, and marta to the weft
    let_in(bench, &priya(), &the_loom()).await;
    let_in(bench, &marta(), &the_loom()).await;
    let_in(bench, &marta(), &the_weft()).await;

    // when: the loom is gone, and only then is a guest's letting in to it heard
    gone(bench, &the_loom(), 1_000).await;
    let_in(
        bench,
        &Agent::Guest(GuestId::from("guest_late")),
        &the_loom(),
    )
    .await;

    // then: nobody is let in to the loom
    for guest in [priya(), marta(), Agent::Guest(GuestId::from("guest_late"))] {
        assert!(!lets_in(bench, &guest, &the_loom()).await);
    }
    // and: marta is still let in to the weft
    assert_eq!(subjects_of(bench, &marta()).await, vec![the_weft()]);
}

pub async fn a_subject_whose_tombstone_is_forgotten_lets_guests_in_again<W: Workbench>(bench: &W) {
    // given: the loom gone, and its going heard again later
    gone(bench, &the_loom(), 1_000).await;
    gone(bench, &the_loom(), 5_000).await;

    // when: the tombstones laid before the second time are forgotten
    let mut transaction = begun(bench).await;
    let forgotten = bench
        .tombstones()
        .forget_laid_before(&mut transaction, at(3_000), 10)
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;

    // then: its tombstone is forgotten, as it keeps the time it was first laid
    assert_eq!(forgotten, 1);
    // and: a guest heard of later is let in to it again
    let_in(bench, &priya(), &the_loom()).await;
    assert!(lets_in(bench, &priya(), &the_loom()).await);
}

pub async fn a_tombstone_the_feature_lays_for_a_subject_itself_shuts_nobody_out<W: Workbench>(
    bench: &W,
) {
    // given: a tombstone of the feature's own, of the loom's kind and id
    let mut transaction = begun(bench).await;
    bench
        .tombstones()
        .lay(&mut transaction, "reading_copy", "copy_loom", at(1_000))
        .await
        .expect("laying should succeed");
    finished(transaction).await;

    // when: priya is let in to the loom
    let_in(bench, &priya(), &the_loom()).await;

    // then: she is let in, as only the subject's going shuts guests out
    assert!(lets_in(bench, &priya(), &the_loom()).await);
}

pub async fn a_shut_out_is_read_within_the_transaction_it_is_kept_in<W: Workbench>(bench: &W) {
    // given: priya let in to the loom
    let_in(bench, &priya(), &the_loom()).await;

    // when: she is shut out in a transaction not finished yet
    let mut transaction = begun(bench).await;
    bench
        .store()
        .shut_out(&mut transaction, &priya(), &the_loom(), 2, at(200))
        .await
        .expect("shutting out should succeed");

    // then: within it she is let in no more
    assert!(
        !bench
            .store()
            .lets_in(Some(&mut transaction), &priya(), &the_loom())
            .await
            .expect("asking should succeed")
    );
    finished(transaction).await;
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone<W: Workbench>(bench: &W) {
    // given: priya let in to the loom in a transaction
    let mut transaction = begun(bench).await;
    bench
        .store()
        .let_in(&mut transaction, &priya(), &the_loom(), 1, at(100))
        .await
        .expect("letting in should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: she is not let in
    assert!(!lets_in(bench, &priya(), &the_loom()).await);
}

pub async fn nobody_but_a_guest_or_an_account_is_let_in<W: Workbench>(bench: &W) {
    // when: the instance and the system are let in to the loom
    let mut transaction = begun(bench).await;
    let refused = [
        bench
            .store()
            .let_in(&mut transaction, &Agent::Local, &the_loom(), 1, at(100))
            .await,
        bench
            .store()
            .let_in(&mut transaction, &Agent::System, &the_loom(), 1, at(100))
            .await,
    ];
    drop(transaction);

    // then: both are refused, as neither is a guest
    assert!(
        refused
            .iter()
            .all(|refused| matches!(refused, Err(GuestAccessError::NoGuest)))
    );
    // and: neither is let in
    assert!(!lets_in(bench, &Agent::Local, &the_loom()).await);
    assert!(!lets_in(bench, &Agent::System, &the_loom()).await);
}

/// Lets a guest in or out of a subject as of a version, told at a time that goes with it, a hundred seconds a version,
/// in a transaction of its own, as a listener does.
async fn told<W: Workbench>(
    bench: &W,
    guest: &Agent,
    subject: &Subject,
    version: u64,
    let_in: bool,
) {
    let told_at = at(i64::try_from(version).expect("a plausible version") * 100);
    told_at_a_time(bench, guest, subject, version, told_at, let_in).await;
}

/// Lets a guest in or out of a subject as of a version, told at a time, in a transaction of its own.
async fn told_at_a_time<W: Workbench>(
    bench: &W,
    guest: &Agent,
    subject: &Subject,
    version: u64,
    told_at: OffsetDateTime,
    let_in: bool,
) {
    let mut transaction = begun(bench).await;
    let store = bench.store();
    match let_in {
        true => {
            store
                .let_in(&mut transaction, guest, subject, version, told_at)
                .await
        }
        false => {
            store
                .shut_out(&mut transaction, guest, subject, version, told_at)
                .await
        }
    }
    .expect("telling who is let in should succeed");
    finished(transaction).await;
}

pub async fn a_guest_shut_out_is_let_in_no_more_until_let_back_in<W: Workbench>(bench: &W) {
    // given: priya let in to the loom and the weft
    told(bench, &priya(), &the_loom(), 1, true).await;
    told(bench, &priya(), &the_weft(), 1, true).await;

    // when: she is shut out of the loom
    told(bench, &priya(), &the_loom(), 2, false).await;

    // then: she is let in to the weft alone
    assert!(!lets_in(bench, &priya(), &the_loom()).await);
    assert_eq!(subjects_of(bench, &priya()).await, vec![the_weft()]);

    // when: she is let back in
    told(bench, &priya(), &the_loom(), 3, true).await;

    // then: she is let in to both again
    assert!(lets_in(bench, &priya(), &the_loom()).await);
}

pub async fn the_newest_word_about_a_guest_holds_whatever_order_the_words_come_in<W: Workbench>(
    bench: &W,
) {
    // given: priya shut out of the loom, and only then is her joining heard, late
    told(bench, &priya(), &the_loom(), 2, false).await;
    told(bench, &priya(), &the_loom(), 1, true).await;

    // then: she is let in nowhere, as being shut out is the newer word
    assert!(!lets_in(bench, &priya(), &the_loom()).await);

    // when: her being let back in is heard, and her being shut out once more again, late
    told(bench, &priya(), &the_loom(), 3, true).await;
    told(bench, &priya(), &the_loom(), 2, false).await;

    // then: she is let in, as being let back in is the newest
    assert!(lets_in(bench, &priya(), &the_loom()).await);
}

/// Forgets a guest on a subject at a time, in a transaction of its own, as a listener does.
async fn forgotten<W: Workbench>(bench: &W, guest: &Agent, subject: &Subject, when: i64) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget_guest(&mut transaction, guest, subject, at(when))
        .await
        .expect("forgetting a guest should succeed");
    finished(transaction).await;
}

pub async fn a_guest_forgotten_is_let_in_again_only_by_a_word_told_after<W: Workbench>(bench: &W) {
    // given: priya let in to the loom and the weft, and marta to the loom
    told(bench, &priya(), &the_loom(), 1, true).await;
    told(bench, &priya(), &the_weft(), 1, true).await;
    told(bench, &marta(), &the_loom(), 1, true).await;

    // when: priya is forgotten on the loom at 1,000, and only then is a word of hers told before heard, late
    forgotten(bench, &priya(), &the_loom(), 1_000).await;
    told_at_a_time(bench, &priya(), &the_loom(), 3, at(300), true).await;

    // then: she is let in to the weft alone, and marta stays let in to the loom
    assert!(!lets_in(bench, &priya(), &the_loom()).await);
    assert_eq!(subjects_of(bench, &priya()).await, vec![the_weft()]);
    assert!(lets_in(bench, &marta(), &the_loom()).await);

    // when: she joins the loom again after, as the first version of the guest she is now
    told_at_a_time(bench, &priya(), &the_loom(), 1, at(2_000), true).await;

    // then: she is let in to the loom again
    assert!(lets_in(bench, &priya(), &the_loom()).await);

    // when: the tombstones laid before 5,000 are forgotten
    let mut transaction = begun(bench).await;
    let let_go = bench
        .store()
        .forget_guest_tombstones_laid_before(&mut transaction, at(5_000), 10)
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;

    // then: hers is let go of
    assert_eq!(let_go, 1);
}

#[macro_export]
macro_rules! conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::conformance_case!($workbench, nobody_is_let_in_before_it_is_heard);
        $crate::conformance_case!($workbench, a_guest_let_in_to_a_subject_sees_it_alone);
        $crate::conformance_case!(
            $workbench,
            a_guest_and_an_account_of_the_same_id_are_kept_apart
        );
        $crate::conformance_case!(
            $workbench,
            an_account_is_let_in_to_several_subjects_and_letting_it_in_again_changes_nothing
        );
        $crate::conformance_case!(
            $workbench,
            once_a_subject_is_gone_nobody_is_let_in_and_a_late_letting_in_brings_nobody_back
        );
        $crate::conformance_case!(
            $workbench,
            a_subject_whose_tombstone_is_forgotten_lets_guests_in_again
        );
        $crate::conformance_case!(
            $workbench,
            a_tombstone_the_feature_lays_for_a_subject_itself_shuts_nobody_out
        );
        $crate::conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::conformance_case!(
            $workbench,
            a_shut_out_is_read_within_the_transaction_it_is_kept_in
        );
        $crate::conformance_case!($workbench, nobody_but_a_guest_or_an_account_is_let_in);
        $crate::conformance_case!(
            $workbench,
            a_guest_shut_out_is_let_in_no_more_until_let_back_in
        );
        $crate::conformance_case!(
            $workbench,
            the_newest_word_about_a_guest_holds_whatever_order_the_words_come_in
        );
        $crate::conformance_case!(
            $workbench,
            a_guest_forgotten_is_let_in_again_only_by_a_word_told_after
        );
    };
}
