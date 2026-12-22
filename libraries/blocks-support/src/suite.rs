use email::AddressDigest;
use eventsourcing::{AccountId, Version};
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

use crate::{Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, KnownBlocks};

/// Where the conformance cases on the blocks kept run: the copy on one backend, and its transactions.
#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: KnownBlocks;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Store> {
        Committing {
            blocks: self.store(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

/// The blocks kept, each write committed in a transaction of its own unless a case hands one over.
pub struct Committing<'a, B> {
    pub blocks: &'a B,
    transactions: &'a dyn Transactions,
}

impl<B: KnownBlocks> Committing<'_, B> {
    pub async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    pub async fn blocked(&self, id: &str, block: &Block, version: u64) {
        let mut transaction = self.begun().await;
        self.blocks
            .remember_blocked(
                &mut transaction,
                &BlockLink::from(id),
                block,
                Version::of(version),
            )
            .await
            .expect("remembering a block should succeed");
        crate::suite::committed(transaction).await;
    }

    pub async fn lifted(&self, id: &str, version: u64) {
        let mut transaction = self.begun().await;
        self.blocks
            .remember_lifted(&mut transaction, &BlockLink::from(id), Version::of(version))
            .await
            .expect("remembering a block lifted should succeed");
        crate::suite::committed(transaction).await;
    }

    pub async fn forgotten(&self, id: &str, at: OffsetDateTime) {
        let mut transaction = self.begun().await;
        self.blocks
            .forget(&mut transaction, &BlockLink::from(id), at)
            .await
            .expect("forgetting a block should succeed");
        crate::suite::committed(transaction).await;
    }

    pub async fn tombstones_forgotten(&self, before: OffsetDateTime, at_most: u64) -> u64 {
        let mut transaction = self.begun().await;
        let forgotten = self
            .blocks
            .forget_tombstones_laid_before(&mut transaction, before, at_most)
            .await
            .expect("forgetting tombstones should succeed");
        crate::suite::committed(transaction).await;

        forgotten
    }

    pub async fn is_blocked(&self, block: &Block) -> bool {
        self.blocks
            .is_blocked(None, block)
            .await
            .expect("asking should succeed")
    }
}

async fn committed(transaction: Transaction) {
    transaction
        .finish()
        .await
        .expect("committing should succeed");
}

/// The account blocking the project from inviting it.
fn by_account(account: &str, project: &str) -> Block {
    Block {
        by: BlockedBy::Account(AccountId::from(account)),
        subject: BlockedSubject::Project(project.to_owned()),
        from: BlockedFrom::Inviting,
    }
}

pub async fn a_block_is_active_for_who_blocks_what_and_nothing_else(
    kept: &Committing<'_, impl KnownBlocks>,
) {
    // given: ada blocking the loom from inviting her
    kept.blocked(
        "block_1",
        &crate::suite::by_account("account_ada", "project_loom"),
        1,
    )
    .await;

    // expect: her block is active, and none by bo, nor one against the shed
    assert!(
        kept.is_blocked(&crate::suite::by_account("account_ada", "project_loom"))
            .await
    );
    assert!(
        !kept
            .is_blocked(&crate::suite::by_account("account_bo", "project_loom"))
            .await
    );
    assert!(
        !kept
            .is_blocked(&crate::suite::by_account("account_ada", "project_shed"))
            .await
    );
}

pub async fn a_block_by_an_address_is_told_apart_from_one_by_an_account(
    kept: &Committing<'_, impl KnownBlocks>,
) {
    // given: an address blocking the loom from inviting it, by its digest
    let by_the_address = Block {
        by: BlockedBy::Address(AddressDigest::kept("digest_lena".to_owned())),
        ..crate::suite::by_account("account_ada", "project_loom")
    };
    kept.blocked("block_1", &by_the_address, 1).await;

    // expect: the address's block is active, and none by an account named like the digest
    assert!(kept.is_blocked(&by_the_address).await);
    assert!(
        !kept
            .is_blocked(&crate::suite::by_account("digest_lena", "project_loom"))
            .await
    );
}

pub async fn an_address_blocking_mail_from_the_instance_is_told_apart_from_its_project_blocks(
    kept: &Committing<'_, impl KnownBlocks>,
) {
    // given: an address blocking mail from the instance, by its digest
    let lena = BlockedBy::Address(AddressDigest::kept("digest_lena".to_owned()));
    let no_mail = Block {
        by: lena.clone(),
        subject: BlockedSubject::Instance,
        from: BlockedFrom::Mailing,
    };
    kept.blocked("block_1", &no_mail, 1).await;

    // expect: its block of mail is active, and it keeps no project out by it
    assert!(kept.is_blocked(&no_mail).await);
    assert!(
        !kept
            .is_blocked(&Block {
                by: lena,
                ..crate::suite::by_account("account_ada", "project_loom")
            })
            .await
    );
}

pub async fn a_block_lifted_is_not_active_until_blocked_again(
    kept: &Committing<'_, impl KnownBlocks>,
) {
    // given: ada blocking the loom, then lifting it
    let block = crate::suite::by_account("account_ada", "project_loom");
    kept.blocked("block_1", &block, 1).await;
    kept.lifted("block_1", 2).await;

    // then: it is not active
    assert!(!kept.is_blocked(&block).await);

    // when: she blocks the loom again
    kept.blocked("block_1", &block, 3).await;

    // then: it is active again
    assert!(kept.is_blocked(&block).await);
}

pub async fn what_is_heard_late_changes_nothing_newer(kept: &Committing<'_, impl KnownBlocks>) {
    // given: ada's block lifted, heard before the block it lifts
    let block = crate::suite::by_account("account_ada", "project_loom");
    kept.lifted("block_1", 2).await;

    // when: the block is heard of late
    kept.blocked("block_1", &block, 1).await;

    // then: it stays lifted
    assert!(!kept.is_blocked(&block).await);

    // when: she blocks the loom again, then the lift is heard once more
    kept.blocked("block_1", &block, 3).await;
    kept.lifted("block_1", 2).await;

    // then: the newest stands, and the block is active
    assert!(kept.is_blocked(&block).await);
}

pub async fn a_block_forgotten_is_not_kept_again_by_what_is_heard_late(
    kept: &Committing<'_, impl KnownBlocks>,
) {
    // given: ada's block forgotten
    let block = crate::suite::by_account("account_ada", "project_loom");
    kept.blocked("block_1", &block, 1).await;
    kept.forgotten("block_1", clock::at(1_000)).await;

    // then: it is not active
    assert!(!kept.is_blocked(&block).await);

    // when: the block is heard of late, made again
    kept.blocked("block_1", &block, 3).await;

    // then: it is not kept again
    assert!(!kept.is_blocked(&block).await);
}

pub async fn tombstones_are_forgotten_oldest_first_and_no_more_than_asked(
    kept: &Committing<'_, impl KnownBlocks>,
) {
    // given: three blocks forgotten at different moments, and one later than asked about
    for (id, seconds) in [
        ("block_b", 3_000),
        ("block_a", 1_000),
        ("block_c", 2_000),
        ("block_d", 9_000),
    ] {
        kept.forgotten(id, clock::at(seconds)).await;
    }

    // when: at most two of those laid before 5_000 are forgotten
    let forgotten = kept.tombstones_forgotten(clock::at(5_000), 2).await;

    // then: two are
    assert_eq!(forgotten, 2);
    // and: the blocks whose tombstones are gone, the oldest two, are kept again when heard of
    for (id, project, kept_again) in [
        ("block_a", "project_a", true),
        ("block_b", "project_b", false),
        ("block_c", "project_c", true),
        ("block_d", "project_d", false),
    ] {
        let block = crate::suite::by_account("account_ada", project);
        kept.blocked(id, &block, 1).await;
        assert_eq!(kept.is_blocked(&block).await, kept_again, "{id}");
    }
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    kept: &Committing<'_, impl KnownBlocks>,
) {
    // given: ada's block remembered in a transaction that is dropped
    let block = crate::suite::by_account("account_ada", "project_loom");
    let mut transaction = kept.begun().await;
    kept.blocks
        .remember_blocked(
            &mut transaction,
            &BlockLink::from("block_1"),
            &block,
            Version::of(1),
        )
        .await
        .expect("remembering a block should succeed");
    drop(transaction);

    // expect: it is not kept
    assert!(!kept.is_blocked(&block).await);
}

pub async fn a_transaction_reads_the_blocks_it_wrote_before_it_commits(
    kept: &Committing<'_, impl KnownBlocks>,
) {
    // given: ada's block remembered in a transaction not yet committed
    let block = crate::suite::by_account("account_ada", "project_loom");
    let mut transaction = kept.begun().await;
    kept.blocks
        .remember_blocked(
            &mut transaction,
            &BlockLink::from("block_1"),
            &block,
            Version::of(1),
        )
        .await
        .expect("remembering a block should succeed");

    // when: the same transaction asks for it and for bo's
    let blocked = kept
        .blocks
        .is_blocked(Some(&mut transaction), &block)
        .await
        .expect("asking should succeed");
    let others_blocked = kept
        .blocks
        .is_blocked(
            Some(&mut transaction),
            &crate::suite::by_account("account_bo", "project_loom"),
        )
        .await
        .expect("asking should succeed");

    // then: it sees ada's block, as a listener holding the transaction must, and no other
    assert!(blocked);
    assert!(!others_blocked);
}

#[doc(hidden)]
#[macro_export]
macro_rules! conformance_case {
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
        $crate::conformance_case!(
            $workbench,
            a_block_is_active_for_who_blocks_what_and_nothing_else
        );
        $crate::conformance_case!(
            $workbench,
            a_block_by_an_address_is_told_apart_from_one_by_an_account
        );
        $crate::conformance_case!(
            $workbench,
            an_address_blocking_mail_from_the_instance_is_told_apart_from_its_project_blocks
        );
        $crate::conformance_case!($workbench, a_block_lifted_is_not_active_until_blocked_again);
        $crate::conformance_case!($workbench, what_is_heard_late_changes_nothing_newer);
        $crate::conformance_case!(
            $workbench,
            a_block_forgotten_is_not_kept_again_by_what_is_heard_late
        );
        $crate::conformance_case!(
            $workbench,
            tombstones_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::conformance_case!(
            $workbench,
            a_transaction_reads_the_blocks_it_wrote_before_it_commits
        );
    };
}
