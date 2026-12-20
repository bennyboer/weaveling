use email::AddressDigest;
use eventsourcing::Version;
use guests_core::{BlockLink, CatalogError, MailBlocks};
use time::OffsetDateTime;
use transacting::{Transactions, Tried};

/// Where the conformance cases on the mail blocks run: the store on one backend, and its transactions.
#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: MailBlocks;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

fn an_address(digest: &str) -> AddressDigest {
    AddressDigest::kept(digest.to_owned())
}

/// The block of the address told at a version, in a transaction of its own, as a listener does.
async fn blocked<W: Workbench>(bench: &W, id: &str, address: &str, version: u64) {
    transacting::retrying!(bench.transactions(), |transaction| {
        bench
            .store()
            .remember_blocked(
                transaction,
                &BlockLink::from(id),
                &crate::mail_blocks_suite::an_address(address),
                Version::of(version),
            )
            .await
            .map_err(Tried::Refused)?;

        Ok(())
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("remembering a block should succeed");
}

/// The block lifted at a version, in a transaction of its own.
async fn lifted<W: Workbench>(bench: &W, id: &str, version: u64) {
    transacting::retrying!(bench.transactions(), |transaction| {
        bench
            .store()
            .remember_lifted(transaction, &BlockLink::from(id), Version::of(version))
            .await
            .map_err(Tried::Refused)?;

        Ok(())
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("remembering a block lifted should succeed");
}

/// The block forgotten at a moment, in a transaction of its own.
async fn forgotten<W: Workbench>(bench: &W, id: &str, at: OffsetDateTime) {
    transacting::retrying!(bench.transactions(), |transaction| {
        bench
            .store()
            .forget(transaction, &BlockLink::from(id), at)
            .await
            .map_err(Tried::Refused)?;

        Ok(())
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("forgetting a block should succeed");
}

async fn tombstones_forgotten<W: Workbench>(
    bench: &W,
    before: OffsetDateTime,
    at_most: u64,
) -> u64 {
    transacting::retrying!(bench.transactions(), |transaction| {
        bench
            .store()
            .forget_tombstones_laid_before(transaction, before, at_most)
            .await
            .map_err(Tried::Refused)
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("forgetting tombstones should succeed")
}

async fn blocks_mail<W: Workbench>(bench: &W, address: &str) -> bool {
    bench
        .store()
        .blocks_mail(&crate::mail_blocks_suite::an_address(address))
        .await
        .expect("asking should succeed")
}

pub async fn a_block_keeps_mail_from_its_address_alone<W: Workbench>(bench: &W) {
    // given: priya's address blocking mail
    crate::mail_blocks_suite::blocked(bench, "block_1", "digest_priya", 1).await;

    // expect: her address gets no mail, and another does
    assert!(crate::mail_blocks_suite::blocks_mail(bench, "digest_priya").await);
    assert!(!crate::mail_blocks_suite::blocks_mail(bench, "digest_jonas").await);
}

pub async fn a_block_lifted_keeps_no_mail_out_until_blocked_again<W: Workbench>(bench: &W) {
    // given: priya's block, then lifted
    crate::mail_blocks_suite::blocked(bench, "block_1", "digest_priya", 1).await;
    crate::mail_blocks_suite::lifted(bench, "block_1", 2).await;

    // then: her address gets mail
    assert!(!crate::mail_blocks_suite::blocks_mail(bench, "digest_priya").await);

    // when: she blocks again
    crate::mail_blocks_suite::blocked(bench, "block_1", "digest_priya", 3).await;

    // then: it gets none again
    assert!(crate::mail_blocks_suite::blocks_mail(bench, "digest_priya").await);
}

pub async fn what_is_heard_late_changes_nothing_newer<W: Workbench>(bench: &W) {
    // given: priya's block lifted, heard before the block it lifts
    crate::mail_blocks_suite::lifted(bench, "block_1", 2).await;

    // when: the block is heard of late
    crate::mail_blocks_suite::blocked(bench, "block_1", "digest_priya", 1).await;

    // then: it stays lifted
    assert!(!crate::mail_blocks_suite::blocks_mail(bench, "digest_priya").await);

    // when: she blocks again, then the lift is heard once more
    crate::mail_blocks_suite::blocked(bench, "block_1", "digest_priya", 3).await;
    crate::mail_blocks_suite::lifted(bench, "block_1", 2).await;

    // then: the newest stands, and her address gets no mail
    assert!(crate::mail_blocks_suite::blocks_mail(bench, "digest_priya").await);
}

pub async fn a_block_forgotten_is_not_kept_again_by_what_is_heard_late<W: Workbench>(bench: &W) {
    // given: priya's block forgotten
    crate::mail_blocks_suite::blocked(bench, "block_1", "digest_priya", 1).await;
    crate::mail_blocks_suite::forgotten(bench, "block_1", clock::at(1_000)).await;

    // then: her address gets mail
    assert!(!crate::mail_blocks_suite::blocks_mail(bench, "digest_priya").await);

    // when: the block is heard of late, made again
    crate::mail_blocks_suite::blocked(bench, "block_1", "digest_priya", 3).await;

    // then: it is not kept again
    assert!(!crate::mail_blocks_suite::blocks_mail(bench, "digest_priya").await);
}

pub async fn tombstones_are_forgotten_oldest_first_and_no_more_than_asked<W: Workbench>(bench: &W) {
    // given: three blocks forgotten at different moments, and one later than asked about
    for (id, seconds) in [
        ("block_b", 3_000),
        ("block_a", 1_000),
        ("block_c", 2_000),
        ("block_d", 9_000),
    ] {
        crate::mail_blocks_suite::forgotten(bench, id, clock::at(seconds)).await;
    }

    // when: at most two of those laid before 5_000 are forgotten
    let forgotten =
        crate::mail_blocks_suite::tombstones_forgotten(bench, clock::at(5_000), 2).await;

    // then: two are
    assert_eq!(forgotten, 2);
    // and: the blocks whose tombstones are gone, the oldest two, are kept again when heard of
    for (id, address, kept_again) in [
        ("block_a", "digest_a", true),
        ("block_b", "digest_b", false),
        ("block_c", "digest_c", true),
        ("block_d", "digest_d", false),
    ] {
        crate::mail_blocks_suite::blocked(bench, id, address, 1).await;
        assert_eq!(
            crate::mail_blocks_suite::blocks_mail(bench, address).await,
            kept_again,
            "{id}"
        );
    }
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone<W: Workbench>(bench: &W) {
    // given: priya's block remembered in a transaction that is dropped
    let mut transaction = bench
        .transactions()
        .begin()
        .await
        .expect("beginning should succeed");
    bench
        .store()
        .remember_blocked(
            &mut transaction,
            &BlockLink::from("block_1"),
            &crate::mail_blocks_suite::an_address("digest_priya"),
            Version::of(1),
        )
        .await
        .expect("remembering a block should succeed");
    drop(transaction);

    // expect: it is not kept
    assert!(!crate::mail_blocks_suite::blocks_mail(bench, "digest_priya").await);
}

macro_rules! mail_blocks_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::mail_blocks_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::mail_blocks_suite::$case(&bench).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! mail_blocks_conformance_tests {
    ($workbench:ty) => {
        $crate::mail_blocks_suite::mail_blocks_conformance_case!(
            $workbench,
            a_block_keeps_mail_from_its_address_alone
        );
        $crate::mail_blocks_suite::mail_blocks_conformance_case!(
            $workbench,
            a_block_lifted_keeps_no_mail_out_until_blocked_again
        );
        $crate::mail_blocks_suite::mail_blocks_conformance_case!(
            $workbench,
            what_is_heard_late_changes_nothing_newer
        );
        $crate::mail_blocks_suite::mail_blocks_conformance_case!(
            $workbench,
            a_block_forgotten_is_not_kept_again_by_what_is_heard_late
        );
        $crate::mail_blocks_suite::mail_blocks_conformance_case!(
            $workbench,
            tombstones_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::mail_blocks_suite::mail_blocks_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
    };
}

pub(crate) use {mail_blocks_conformance_case, mail_blocks_conformance_tests};
