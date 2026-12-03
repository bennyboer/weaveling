use assets_core::{GuestReaders, ReadingCopyLink};
use eventsourcing::GuestId;
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: GuestReaders;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(seconds).expect("a plausible moment")
}

fn a_copy(named: &str) -> ReadingCopyLink {
    ReadingCopyLink::from(named)
}

async fn begun<W: Workbench>(bench: &W) -> Transaction {
    bench
        .transactions()
        .begin()
        .await
        .expect("beginning should succeed")
}

async fn joined<W: Workbench>(bench: &W, guest: &str, copy: &str) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .joined(&mut transaction, &GuestId::from(guest), &a_copy(copy))
        .await
        .expect("keeping a guest should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

async fn deleted<W: Workbench>(bench: &W, copy: &str, seconds: i64) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .copy_deleted(&mut transaction, &a_copy(copy), at(seconds))
        .await
        .expect("forgetting a copy's guests should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

async fn copy_of<W: Workbench>(bench: &W, guest: &str) -> Option<ReadingCopyLink> {
    let mut transaction = begun(bench).await;
    let copy = bench
        .store()
        .copy_of(&mut transaction, &GuestId::from(guest))
        .await
        .expect("asking should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    copy
}

async fn forgotten<W: Workbench>(bench: &W, before: i64, at_most: u64) -> u64 {
    let mut transaction = begun(bench).await;
    let forgotten = bench
        .store()
        .forget_tombstones_laid_before(&mut transaction, at(before), at_most)
        .await
        .expect("forgetting should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    forgotten
}

pub async fn a_guest_is_kept_with_the_copy_they_joined_the_first_heard<W: Workbench>(bench: &W) {
    // given: priya joined the copy for lena, heard of again with another, and jonas joined another
    joined(bench, "guest_priya", "copy_lena").await;
    joined(bench, "guest_priya", "copy_otto").await;
    joined(bench, "guest_jonas", "copy_otto").await;

    // then: each is kept with the copy first heard
    assert_eq!(
        copy_of(bench, "guest_priya").await,
        Some(a_copy("copy_lena"))
    );
    assert_eq!(
        copy_of(bench, "guest_jonas").await,
        Some(a_copy("copy_otto"))
    );
    // and: a guest never heard of is kept with none
    assert_eq!(copy_of(bench, "guest_mallory").await, None);
}

pub async fn a_deleted_copy_s_guests_are_forgotten_and_one_heard_of_late_is_kept_nowhere<
    W: Workbench,
>(
    bench: &W,
) {
    // given: priya joined the copy for lena, and jonas another
    joined(bench, "guest_priya", "copy_lena").await;
    joined(bench, "guest_jonas", "copy_otto").await;

    // when: the copy for lena is deleted, and lena is heard of as joining it only then
    deleted(bench, "copy_lena", 1_000).await;
    joined(bench, "guest_lena", "copy_lena").await;

    // then: neither is kept, and jonas still is
    assert_eq!(copy_of(bench, "guest_priya").await, None);
    assert_eq!(
        copy_of(bench, "guest_lena").await,
        None,
        "the deleted copy's tombstone keeps a late guest away"
    );
    assert_eq!(
        copy_of(bench, "guest_jonas").await,
        Some(a_copy("copy_otto"))
    );
}

pub async fn tombstones_laid_long_ago_are_let_go_the_oldest_first<W: Workbench>(bench: &W) {
    // given: two copies deleted, one long ago and one later
    deleted(bench, "copy_lena", 1_000).await;
    deleted(bench, "copy_otto", 2_000).await;

    // expect: none is let go of before its time, and then one at a time, the oldest first
    assert_eq!(forgotten(bench, 999, 10).await, 0);
    assert_eq!(forgotten(bench, 3_000, 1).await, 1);
    joined(bench, "guest_priya", "copy_lena").await;
    assert_eq!(
        copy_of(bench, "guest_priya").await,
        Some(a_copy("copy_lena")),
        "the oldest tombstone was let go of first"
    );
    assert_eq!(forgotten(bench, 3_000, 10).await, 1);
}

pub async fn a_guest_kept_in_a_transaction_that_is_dropped_is_not_kept<W: Workbench>(bench: &W) {
    // given: priya kept in a transaction
    let mut transaction = begun(bench).await;
    bench
        .store()
        .joined(
            &mut transaction,
            &GuestId::from("guest_priya"),
            &a_copy("copy_lena"),
        )
        .await
        .expect("keeping a guest should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: she is not kept
    assert_eq!(copy_of(bench, "guest_priya").await, None);
}

#[macro_export]
macro_rules! guest_readers_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::guest_readers_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::guest_readers_suite::$case(&bench).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! guest_readers_conformance_tests {
    ($workbench:ty) => {
        $crate::guest_readers_conformance_case!(
            $workbench,
            a_guest_is_kept_with_the_copy_they_joined_the_first_heard
        );
        $crate::guest_readers_conformance_case!(
            $workbench,
            a_deleted_copy_s_guests_are_forgotten_and_one_heard_of_late_is_kept_nowhere
        );
        $crate::guest_readers_conformance_case!(
            $workbench,
            tombstones_laid_long_ago_are_let_go_the_oldest_first
        );
        $crate::guest_readers_conformance_case!(
            $workbench,
            a_guest_kept_in_a_transaction_that_is_dropped_is_not_kept
        );
    };
}
