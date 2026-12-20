use std::collections::HashMap;

use eventsourcing::AccountId;
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

use crate::AccountNameCatalog;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: AccountNameCatalog;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

fn an_account(named: &str) -> AccountId {
    AccountId::from(named)
}

fn at(seconds: i64) -> OffsetDateTime {
    clock::at(seconds)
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

async fn named<W: Workbench>(bench: &W, account: &str, name: &str) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember_name(&mut transaction, &an_account(account), name)
        .await
        .expect("remembering should succeed");
    finished(transaction).await;
}

async fn gone<W: Workbench>(bench: &W, account: &str, laid: OffsetDateTime) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget_name(&mut transaction, &an_account(account), laid)
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;
}

async fn tombstones_forgotten<W: Workbench>(
    bench: &W,
    before: OffsetDateTime,
    at_most: u64,
) -> u64 {
    let mut transaction = begun(bench).await;
    let forgotten = bench
        .store()
        .forget_tombstones_laid_before(&mut transaction, before, at_most)
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;

    forgotten
}

async fn names_of<W: Workbench>(bench: &W, accounts: &[&str]) -> HashMap<AccountId, String> {
    let asked: Vec<AccountId> = accounts.iter().map(|account| an_account(account)).collect();

    bench
        .store()
        .names_of(&asked)
        .await
        .expect("asking should succeed")
}

fn names(pairs: &[(&str, &str)]) -> HashMap<AccountId, String> {
    pairs
        .iter()
        .map(|(account, name)| (an_account(account), (*name).to_owned()))
        .collect()
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone<W: Workbench>(bench: &W) {
    // given: a name kept
    named(bench, "account_hedy", "Hedy").await;

    // when: in a transaction that is dropped, another name is kept and the first forgotten
    {
        let mut transaction = begun(bench).await;
        bench
            .store()
            .remember_name(&mut transaction, &an_account("account_ada"), "Ada")
            .await
            .expect("remembering should succeed");
        bench
            .store()
            .forget_name(&mut transaction, &an_account("account_hedy"), at(10))
            .await
            .expect("forgetting should succeed");
    }

    // then: only what was there before stands
    assert_eq!(
        names_of(bench, &["account_hedy", "account_ada"]).await,
        names(&[("account_hedy", "Hedy")])
    );
}

pub async fn the_names_asked_for_are_those_kept<W: Workbench>(bench: &W) {
    // given: three names kept
    for (account, name) in [
        ("account_hedy", "Hedy"),
        ("account_ada", "Ada"),
        ("account_otto", "Otto"),
    ] {
        named(bench, account, name).await;
    }

    // expect: the names of those asked for that are kept, and none for an account never heard of
    assert_eq!(
        names_of(bench, &["account_hedy", "account_ada", "account_unheard"]).await,
        names(&[("account_hedy", "Hedy"), ("account_ada", "Ada")])
    );
    // and: none for nobody asked for
    assert_eq!(names_of(bench, &[]).await, names(&[]));
}

pub async fn one_name_asked_for_is_the_one_kept_or_none<W: Workbench>(bench: &W) {
    // given: a name kept
    named(bench, "account_hedy", "Hedy").await;

    // expect: the name of the account asked for
    assert_eq!(
        bench
            .store()
            .name_of(&an_account("account_hedy"))
            .await
            .expect("asking should succeed")
            .as_deref(),
        Some("Hedy")
    );
    // and: none for an account never heard of
    assert_eq!(
        bench
            .store()
            .name_of(&an_account("account_unheard"))
            .await
            .expect("asking should succeed"),
        None
    );
}

pub async fn a_name_signed_up_with_again_replaces_the_one_kept<W: Workbench>(bench: &W) {
    // given: a name kept
    named(bench, "account_hedy", "Hedy").await;

    // when: the account's sign-up is heard again with another name
    named(bench, "account_hedy", "Hedy Lamarr").await;

    // then: the newer name is kept
    assert_eq!(
        names_of(bench, &["account_hedy"]).await,
        names(&[("account_hedy", "Hedy Lamarr")])
    );
}

pub async fn a_deleted_account_loses_its_name_and_a_late_sign_up_does_not_bring_it_back<
    W: Workbench,
>(
    bench: &W,
) {
    // given: two names kept
    named(bench, "account_hedy", "Hedy").await;
    named(bench, "account_ada", "Ada").await;

    // when: one account is deleted, and its sign-up arrives once more
    gone(bench, "account_hedy", at(10)).await;
    named(bench, "account_hedy", "Hedy").await;

    // then: its name is gone, and the other stays
    assert_eq!(
        names_of(bench, &["account_hedy", "account_ada"]).await,
        names(&[("account_ada", "Ada")])
    );
}

pub async fn a_deletion_heard_before_the_sign_up_keeps_the_name_away<W: Workbench>(bench: &W) {
    // when: an account's deletion arrives before its sign-up
    gone(bench, "account_hedy", at(10)).await;
    named(bench, "account_hedy", "Hedy").await;

    // then: its name is never kept
    assert_eq!(names_of(bench, &["account_hedy"]).await, names(&[]));
}

pub async fn old_tombstones_are_forgotten_oldest_first_and_no_more_than_asked<W: Workbench>(
    bench: &W,
) {
    // given: three accounts deleted one after another, and one more lately
    for (account, laid) in [
        ("account_first", 10),
        ("account_second", 20),
        ("account_third", 30),
        ("account_late", 1_000),
    ] {
        gone(bench, account, at(laid)).await;
    }

    // when: tombstones laid before the late one are forgotten, two at a time
    let first = tombstones_forgotten(bench, at(500), 2).await;

    // then: the two oldest are forgotten, so those accounts may be named again, and the third not
    assert_eq!(first, 2);
    for account in ["account_first", "account_second", "account_third"] {
        named(bench, account, "Again").await;
    }
    assert_eq!(
        names_of(bench, &["account_first", "account_second", "account_third"]).await,
        names(&[("account_first", "Again"), ("account_second", "Again")])
    );

    // when: they are forgotten once more
    let then = tombstones_forgotten(bench, at(500), 2).await;

    // then: only the one left before the late one is
    assert_eq!(then, 1);
    // and: the late tombstone still keeps its account's name away
    named(bench, "account_late", "Late").await;
    assert_eq!(names_of(bench, &["account_late"]).await, names(&[]));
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
        $crate::conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::conformance_case!($workbench, the_names_asked_for_are_those_kept);
        $crate::conformance_case!($workbench, one_name_asked_for_is_the_one_kept_or_none);
        $crate::conformance_case!(
            $workbench,
            a_name_signed_up_with_again_replaces_the_one_kept
        );
        $crate::conformance_case!(
            $workbench,
            a_deleted_account_loses_its_name_and_a_late_sign_up_does_not_bring_it_back
        );
        $crate::conformance_case!(
            $workbench,
            a_deletion_heard_before_the_sign_up_keeps_the_name_away
        );
        $crate::conformance_case!(
            $workbench,
            old_tombstones_are_forgotten_oldest_first_and_no_more_than_asked
        );
    };
}
