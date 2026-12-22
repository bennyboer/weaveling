use std::collections::{HashMap, HashSet};

use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use speech::Language;
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

use crate::{
    AccountAddresses, AccountLanguages, AccountNames, AccountPeople, KnownAccounts, Person,
};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: KnownAccounts + AccountPeople + AccountLanguages;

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
    KnownAccounts::remember_name(bench.store(), &mut transaction, &an_account(account), name)
        .await
        .expect("remembering should succeed");
    finished(transaction).await;
}

async fn addressed<W: Workbench>(bench: &W, account: &str, address: &str) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember_address(&mut transaction, &an_account(account), &an_address(address))
        .await
        .expect("remembering should succeed");
    finished(transaction).await;
}

async fn speaking<W: Workbench>(bench: &W, account: &str, language: Language, version: u64) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember_language(
            &mut transaction,
            &an_account(account),
            language,
            Version::of(version),
        )
        .await
        .expect("remembering should succeed");
    finished(transaction).await;
}

fn an_address(address: &str) -> EmailAddress {
    EmailAddress::new(address).expect("the address is well formed")
}

async fn account_at<W: Workbench>(bench: &W, address: &str) -> Option<AccountId> {
    bench
        .store()
        .account_at(None, &an_address(address))
        .await
        .expect("asking should succeed")
}

async fn address_of<W: Workbench>(bench: &W, account: &str) -> Option<EmailAddress> {
    bench
        .store()
        .address_of(None, &an_account(account))
        .await
        .expect("asking should succeed")
}

async fn language_of<W: Workbench>(bench: &W, account: &str) -> Option<Language> {
    bench
        .store()
        .language_of(None, &an_account(account))
        .await
        .expect("asking should succeed")
}

async fn people<W: Workbench>(bench: &W, accounts: &[&str]) -> Vec<Person> {
    let asked: Vec<AccountId> = accounts.iter().map(|account| an_account(account)).collect();

    bench
        .store()
        .people(None, &asked)
        .await
        .expect("asking should succeed")
}

fn a_person(account: &str, name: &str, address: &str) -> Person {
    Person {
        account: an_account(account),
        name: name.to_owned(),
        email: an_address(address),
    }
}

async fn gone<W: Workbench>(bench: &W, account: &str, laid: OffsetDateTime) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget(&mut transaction, &an_account(account), laid)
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
    let forgotten = KnownAccounts::forget_tombstones_laid_before(
        bench.store(),
        &mut transaction,
        before,
        at_most,
    )
    .await
    .expect("forgetting should succeed");
    finished(transaction).await;

    forgotten
}

async fn names_of<W: Workbench>(bench: &W, accounts: &[&str]) -> HashMap<AccountId, String> {
    let asked: Vec<AccountId> = accounts.iter().map(|account| an_account(account)).collect();

    AccountNames::names_of(bench.store(), &asked)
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
        KnownAccounts::remember_name(
            bench.store(),
            &mut transaction,
            &an_account("account_ada"),
            "Ada",
        )
        .await
        .expect("remembering should succeed");
        bench
            .store()
            .forget(&mut transaction, &an_account("account_hedy"), at(10))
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
        AccountNames::name_of(bench.store(), &an_account("account_hedy"))
            .await
            .expect("asking should succeed")
            .as_deref(),
        Some("Hedy")
    );
    // and: none for an account never heard of
    assert_eq!(
        AccountNames::name_of(bench.store(), &an_account("account_unheard"))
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

pub async fn the_parts_heard_one_by_one_make_up_one_person<W: Workbench>(bench: &W) {
    // given: hedy's name, address and language heard one by one
    named(bench, "account_hedy", "Hedy").await;
    addressed(bench, "account_hedy", "hedy@example.org").await;
    speaking(bench, "account_hedy", Language::German, 2).await;
    // and: ada's name alone
    named(bench, "account_ada", "Ada").await;

    // expect: hedy is a person with her name and address
    assert_eq!(
        people(bench, &["account_hedy", "account_ada", "account_unheard"]).await,
        vec![a_person("account_hedy", "Hedy", "hedy@example.org")],
        "only an account with both a name and an address is a person"
    );
    // and: her address and language are hers
    assert_eq!(
        address_of(bench, "account_hedy").await,
        Some(an_address("hedy@example.org"))
    );
    assert_eq!(
        language_of(bench, "account_hedy").await,
        Some(Language::German)
    );
    // and: ada has a name, but no address and no language
    assert_eq!(address_of(bench, "account_ada").await, None);
    assert_eq!(language_of(bench, "account_ada").await, None);
}

pub async fn people_are_ordered_by_account<W: Workbench>(bench: &W) {
    // given: three people heard in no particular order
    for (account, name) in [
        ("account_otto", "Otto"),
        ("account_ada", "Ada"),
        ("account_hedy", "Hedy"),
    ] {
        named(bench, account, name).await;
        addressed(bench, account, &format!("{name}@example.org")).await;
    }

    // expect: they are answered ordered by account
    assert_eq!(
        people(bench, &["account_otto", "account_hedy", "account_ada"]).await,
        vec![
            a_person("account_ada", "Ada", "ada@example.org"),
            a_person("account_hedy", "Hedy", "hedy@example.org"),
            a_person("account_otto", "Otto", "otto@example.org"),
        ]
    );
}

pub async fn an_address_belongs_to_the_account_heard_with_it_last<W: Workbench>(bench: &W) {
    // given: hedy heard with an address
    named(bench, "account_hedy", "Hedy").await;
    addressed(bench, "account_hedy", "hedy@example.org").await;

    // when: a newer account is heard with the same address
    addressed(bench, "account_hedy_again", "hedy@example.org").await;

    // then: the address leads to the newer account
    assert_eq!(
        account_at(bench, "hedy@example.org").await,
        Some(an_account("account_hedy_again"))
    );
    // and: hedy keeps her name but has no address any more
    assert_eq!(address_of(bench, "account_hedy").await, None);
    assert_eq!(
        AccountNames::names_of(bench.store(), &[an_account("account_hedy")])
            .await
            .expect("asking should succeed"),
        names(&[("account_hedy", "Hedy")])
    );
    // and: an address nobody has leads to no account
    assert_eq!(account_at(bench, "nobody@example.org").await, None);
}

pub async fn a_forgotten_account_is_kept_again_by_no_part_heard_late<W: Workbench>(bench: &W) {
    // given: hedy forgotten, as her account was deleted
    gone(bench, "account_hedy", at(10)).await;

    // when: her name, address and language are heard late
    named(bench, "account_hedy", "Hedy").await;
    addressed(bench, "account_hedy", "hedy@example.org").await;
    speaking(bench, "account_hedy", Language::German, 2).await;

    // then: nothing of her is kept
    assert_eq!(
        people(bench, &["account_hedy"]).await,
        Vec::new(),
        "a deleted account's name and address must not come back with a sign-up heard late"
    );
    assert_eq!(address_of(bench, "account_hedy").await, None);
    assert_eq!(language_of(bench, "account_hedy").await, None);
    assert_eq!(account_at(bench, "hedy@example.org").await, None);
}

pub async fn a_forgotten_account_heard_late_takes_no_address_away<W: Workbench>(bench: &W) {
    // given: hedy forgotten
    gone(bench, "account_hedy", at(10)).await;
    // and: a newer account heard with her old address
    addressed(bench, "account_hedy_again", "hedy@example.org").await;

    // when: hedy's own address is heard late
    addressed(bench, "account_hedy", "hedy@example.org").await;

    // then: the address still leads to the newer account
    assert_eq!(
        account_at(bench, "hedy@example.org").await,
        Some(an_account("account_hedy_again")),
        "an address heard late must not be taken from whoever has it now"
    );
}

pub async fn forgetting_an_account_forgets_every_part_of_it<W: Workbench>(bench: &W) {
    // given: hedy and ada, each with every part
    for (account, name) in [("account_hedy", "Hedy"), ("account_ada", "Ada")] {
        named(bench, account, name).await;
        addressed(bench, account, &format!("{name}@example.org")).await;
        speaking(bench, account, Language::Spanish, 1).await;
    }

    // when: hedy is forgotten
    gone(bench, "account_hedy", at(10)).await;

    // then: nothing of hedy is kept
    assert_eq!(address_of(bench, "account_hedy").await, None);
    assert_eq!(language_of(bench, "account_hedy").await, None);
    assert_eq!(account_at(bench, "hedy@example.org").await, None);
    // and: ada is kept whole
    assert_eq!(
        people(bench, &["account_hedy", "account_ada"]).await,
        vec![a_person("account_ada", "Ada", "ada@example.org")]
    );
    assert_eq!(
        language_of(bench, "account_ada").await,
        Some(Language::Spanish)
    );
}

pub async fn a_language_older_than_the_one_kept_is_passed_over<W: Workbench>(bench: &W) {
    // given: hedy speaks german as of her third version
    speaking(bench, "account_hedy", Language::German, 3).await;

    // when: an older language is heard late, and then a newer one
    speaking(bench, "account_hedy", Language::French, 2).await;
    let after_the_older = language_of(bench, "account_hedy").await;
    speaking(bench, "account_hedy", Language::Portuguese, 4).await;

    // then: the older one changed nothing
    assert_eq!(after_the_older, Some(Language::German));
    // and: the newer one is kept
    assert_eq!(
        language_of(bench, "account_hedy").await,
        Some(Language::Portuguese)
    );
}

pub async fn the_accounts_deleted_are_told_among_those_asked_while_their_tombstones_last<
    W: Workbench,
>(
    bench: &W,
) {
    // given: ada deleted at 100, and grace known
    named(bench, "account_grace", "Grace").await;
    gone(bench, "account_ada", at(100)).await;

    // when: bo is deleted in a transaction not finished yet
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget(&mut transaction, &an_account("account_bo"), at(200))
        .await
        .expect("forgetting should succeed");

    // then: within it ada and bo are told deleted, and grace is not
    let asked = [
        an_account("account_ada"),
        an_account("account_bo"),
        an_account("account_grace"),
    ];
    assert_eq!(
        bench
            .store()
            .deleted_among(Some(&mut transaction), &asked)
            .await
            .expect("asking should succeed"),
        HashSet::from([an_account("account_ada"), an_account("account_bo")])
    );
    finished(transaction).await;

    // when: the tombstones laid before 300 are forgotten
    tombstones_forgotten(bench, at(300), 10).await;

    // then: nobody is told deleted any more
    assert!(
        bench
            .store()
            .deleted_among(None, &asked)
            .await
            .expect("asking should succeed")
            .is_empty()
    );
}

pub async fn a_transaction_reads_what_it_wrote_before_it_commits<W: Workbench>(bench: &W) {
    // given: a transaction that keeps hedy's every part, not finished yet
    let mut transaction = begun(bench).await;
    KnownAccounts::remember_name(
        bench.store(),
        &mut transaction,
        &an_account("account_hedy"),
        "Hedy",
    )
    .await
    .expect("remembering should succeed");
    bench
        .store()
        .remember_address(
            &mut transaction,
            &an_account("account_hedy"),
            &an_address("hedy@example.org"),
        )
        .await
        .expect("remembering should succeed");
    bench
        .store()
        .remember_language(
            &mut transaction,
            &an_account("account_hedy"),
            Language::German,
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");

    // when: it reads them back
    let address = bench
        .store()
        .address_of(Some(&mut transaction), &an_account("account_hedy"))
        .await
        .expect("asking should succeed");
    let account = bench
        .store()
        .account_at(Some(&mut transaction), &an_address("hedy@example.org"))
        .await
        .expect("asking should succeed");
    let language = bench
        .store()
        .language_of(Some(&mut transaction), &an_account("account_hedy"))
        .await
        .expect("asking should succeed");
    let people = bench
        .store()
        .people(Some(&mut transaction), &[an_account("account_hedy")])
        .await
        .expect("asking should succeed");
    finished(transaction).await;

    // then: it sees what it wrote
    assert_eq!(address, Some(an_address("hedy@example.org")));
    assert_eq!(account, Some(an_account("account_hedy")));
    assert_eq!(language, Some(Language::German));
    assert_eq!(
        people,
        vec![a_person("account_hedy", "Hedy", "hedy@example.org")]
    );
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
        $crate::conformance_case!($workbench, the_parts_heard_one_by_one_make_up_one_person);
        $crate::conformance_case!($workbench, people_are_ordered_by_account);
        $crate::conformance_case!(
            $workbench,
            an_address_belongs_to_the_account_heard_with_it_last
        );
        $crate::conformance_case!(
            $workbench,
            a_forgotten_account_is_kept_again_by_no_part_heard_late
        );
        $crate::conformance_case!(
            $workbench,
            a_forgotten_account_heard_late_takes_no_address_away
        );
        $crate::conformance_case!($workbench, forgetting_an_account_forgets_every_part_of_it);
        $crate::conformance_case!(
            $workbench,
            a_language_older_than_the_one_kept_is_passed_over
        );
        $crate::conformance_case!(
            $workbench,
            a_transaction_reads_what_it_wrote_before_it_commits
        );
        $crate::conformance_case!(
            $workbench,
            the_accounts_deleted_are_told_among_those_asked_while_their_tombstones_last
        );
    };
}
