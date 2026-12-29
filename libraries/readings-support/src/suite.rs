use std::collections::{HashMap, HashSet};

use eventsourcing::Version;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::{KnownReadingCopies, Opening, ReadingCopyNames, ReadingCopyOpenings};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: KnownReadingCopies + ReadingCopyOpenings + ReadingCopyNames;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn tombstones(&self) -> &dyn Tombstones;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

const LOOM: &str = "project_loom";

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

async fn opened<W: Workbench>(bench: &W, copy: &str, until: Option<i64>, version: u64) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember_opening(
            &mut transaction,
            copy,
            LOOM,
            until.map(at),
            Version::of(version),
        )
        .await
        .expect("remembering should succeed");
    finished(transaction).await;
}

async fn named<W: Workbench>(bench: &W, copy: &str, name: &str, version: u64) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember_name(&mut transaction, copy, LOOM, name, Version::of(version))
        .await
        .expect("remembering should succeed");
    finished(transaction).await;
}

async fn gone<W: Workbench>(bench: &W, copy: &str, laid: OffsetDateTime) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget(&mut transaction, copy, laid)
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
        .tombstones()
        .forget_laid_before(&mut transaction, before, at_most)
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;

    forgotten
}

async fn openings_of<W: Workbench>(bench: &W, copies: &[&str]) -> HashMap<String, Opening> {
    bench
        .store()
        .openings_of(None, copies)
        .await
        .expect("asking should succeed")
}

async fn open_until<W: Workbench>(bench: &W, copy: &str) -> Option<Option<OffsetDateTime>> {
    bench
        .store()
        .opening_of(None, copy)
        .await
        .expect("asking should succeed")
        .map(|opening| opening.open_until)
}

async fn closed_before<W: Workbench>(bench: &W, before: OffsetDateTime) -> Vec<String> {
    bench
        .store()
        .closed_before(None, before)
        .await
        .expect("asking should succeed")
}

async fn names_of<W: Workbench>(bench: &W, copies: &[&str]) -> HashMap<String, String> {
    bench
        .store()
        .names_of(None, copies)
        .await
        .expect("asking should succeed")
}

async fn name_of<W: Workbench>(bench: &W, copy: &str) -> Option<String> {
    bench
        .store()
        .name_of(None, copy)
        .await
        .expect("asking should succeed")
}

async fn deleted_among<W: Workbench>(bench: &W, copies: &[&str]) -> HashSet<String> {
    bench
        .store()
        .deleted_among(None, copies)
        .await
        .expect("asking should succeed")
}

async fn is_deleted<W: Workbench>(bench: &W, copy: &str) -> bool {
    bench
        .store()
        .is_deleted(None, copy)
        .await
        .expect("asking should succeed")
}

fn opening(until: Option<i64>) -> Opening {
    Opening {
        project: LOOM.to_owned(),
        open_until: until.map(at),
    }
}

fn names(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(copy, name)| ((*copy).to_owned(), (*name).to_owned()))
        .collect()
}

fn copies(listed: &[&str]) -> HashSet<String> {
    listed.iter().map(|copy| (*copy).to_owned()).collect()
}

fn listed(copies: &[&str]) -> Vec<String> {
    copies.iter().map(|copy| (*copy).to_owned()).collect()
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone<W: Workbench>(bench: &W) {
    // given: a copy named and open
    named(bench, "copy_loom", "For Ada", 1).await;
    opened(bench, "copy_loom", Some(100), 1).await;

    // when: in a transaction that is dropped, another copy is named and opened and the first forgotten
    {
        let mut transaction = begun(bench).await;
        bench
            .store()
            .remember_name(
                &mut transaction,
                "copy_mill",
                LOOM,
                "For Bo",
                Version::of(1),
            )
            .await
            .expect("remembering should succeed");
        bench
            .store()
            .remember_opening(&mut transaction, "copy_mill", LOOM, None, Version::of(1))
            .await
            .expect("remembering should succeed");
        bench
            .store()
            .forget(&mut transaction, "copy_loom", at(10))
            .await
            .expect("forgetting should succeed");
    }

    // then: only what was there before stands
    assert_eq!(
        names_of(bench, &["copy_loom", "copy_mill"]).await,
        names(&[("copy_loom", "For Ada")])
    );
    assert_eq!(
        openings_of(bench, &["copy_loom", "copy_mill"]).await,
        HashMap::from([("copy_loom".to_owned(), opening(Some(100)))])
    );
    // and: nothing was deleted
    assert!(!is_deleted(bench, "copy_loom").await);
}

pub async fn the_openings_asked_for_are_those_heard<W: Workbench>(bench: &W) {
    // given: a copy open until a time, one open with no end, and one only named
    opened(bench, "copy_loom", Some(100), 1).await;
    opened(bench, "copy_mill", None, 1).await;
    named(bench, "copy_dyer", "For Cy", 1).await;

    // expect: the openings of those asked for that were heard, none for one only named or never heard of
    assert_eq!(
        openings_of(
            bench,
            &["copy_loom", "copy_mill", "copy_dyer", "copy_unheard"]
        )
        .await,
        HashMap::from([
            ("copy_loom".to_owned(), opening(Some(100))),
            ("copy_mill".to_owned(), opening(None)),
        ])
    );
    // and: one asked for alone
    assert_eq!(open_until(bench, "copy_mill").await, Some(None));
    assert_eq!(open_until(bench, "copy_dyer").await, None);
    // and: none for no copy asked for
    assert_eq!(openings_of(bench, &[]).await, HashMap::new());
}

pub async fn the_names_asked_for_are_those_kept<W: Workbench>(bench: &W) {
    // given: two names kept, and a copy only opened
    named(bench, "copy_loom", "For Ada", 1).await;
    named(bench, "copy_mill", "For Bo", 1).await;
    opened(bench, "copy_dyer", Some(100), 1).await;

    // expect: the names of those asked for that are kept, none for one only opened or never heard of
    assert_eq!(
        names_of(
            bench,
            &["copy_loom", "copy_mill", "copy_dyer", "copy_unheard"]
        )
        .await,
        names(&[("copy_loom", "For Ada"), ("copy_mill", "For Bo")])
    );
    // and: one asked for alone
    assert_eq!(name_of(bench, "copy_mill").await.as_deref(), Some("For Bo"));
    assert_eq!(name_of(bench, "copy_dyer").await, None);
    // and: none for no copy asked for
    assert_eq!(names_of(bench, &[]).await, names(&[]));
}

pub async fn an_opening_older_than_the_one_kept_is_passed_over<W: Workbench>(bench: &W) {
    // given: a copy extended at its third version to stay open with no end
    opened(bench, "copy_loom", None, 3).await;

    // when: its opening from the second version is heard late, and then the same version again
    opened(bench, "copy_loom", Some(100), 2).await;
    opened(bench, "copy_loom", Some(200), 3).await;

    // then: the newest opening heard first is kept
    assert_eq!(open_until(bench, "copy_loom").await, Some(None));

    // when: a newer opening is heard
    opened(bench, "copy_loom", Some(300), 4).await;

    // then: it is kept
    assert_eq!(open_until(bench, "copy_loom").await, Some(Some(at(300))));
}

pub async fn a_name_older_than_the_one_kept_is_passed_over<W: Workbench>(bench: &W) {
    // given: a copy renamed at its third version
    named(bench, "copy_loom", "For Ada and Bo", 3).await;

    // when: its name from the second version is heard late, and then the same version again
    named(bench, "copy_loom", "For Ada", 2).await;
    named(bench, "copy_loom", "For Cy", 3).await;

    // then: the newest name heard first is kept
    assert_eq!(
        name_of(bench, "copy_loom").await.as_deref(),
        Some("For Ada and Bo")
    );

    // when: a newer name is heard
    named(bench, "copy_loom", "For Everyone", 4).await;

    // then: it is kept
    assert_eq!(
        name_of(bench, "copy_loom").await.as_deref(),
        Some("For Everyone")
    );
}

pub async fn the_parts_heard_one_by_one_are_kept_apart<W: Workbench>(bench: &W) {
    // given: a copy whose name is heard at a newer version than its opening
    opened(bench, "copy_loom", Some(100), 1).await;
    named(bench, "copy_loom", "For Ada", 5).await;

    // when: its opening is heard at a version between them
    opened(bench, "copy_loom", Some(200), 3).await;

    // then: the opening is kept, as no newer opening was heard
    assert_eq!(open_until(bench, "copy_loom").await, Some(Some(at(200))));
    // and: the name stays
    assert_eq!(
        name_of(bench, "copy_loom").await.as_deref(),
        Some("For Ada")
    );
}

pub async fn a_name_heard_before_the_opening_waits_for_it<W: Workbench>(bench: &W) {
    // given: a copy whose name is heard before it is opened
    named(bench, "copy_loom", "For Ada", 2).await;

    // then: it has a name but no opening yet
    assert_eq!(
        name_of(bench, "copy_loom").await.as_deref(),
        Some("For Ada")
    );
    assert_eq!(open_until(bench, "copy_loom").await, None);
    assert_eq!(closed_before(bench, at(1_000)).await, listed(&[]));

    // when: its making is heard
    opened(bench, "copy_loom", Some(100), 1).await;

    // then: it is open as made, of its project
    assert_eq!(
        openings_of(bench, &["copy_loom"]).await,
        HashMap::from([("copy_loom".to_owned(), opening(Some(100)))])
    );
    // and: its newer name stays
    assert_eq!(
        name_of(bench, "copy_loom").await.as_deref(),
        Some("For Ada")
    );
}

pub async fn the_copies_closed_before_a_time_are_told_the_earliest_first<W: Workbench>(bench: &W) {
    // given: copies closing at different times, one open with no end, and one only named
    opened(bench, "copy_loom", Some(300), 1).await;
    opened(bench, "copy_mill", Some(100), 1).await;
    opened(bench, "copy_dyer", Some(500), 1).await;
    opened(bench, "copy_weave", None, 1).await;
    named(bench, "copy_spin", "For Ada", 1).await;
    // and: one closed long ago, but deleted
    opened(bench, "copy_gone", Some(50), 1).await;
    gone(bench, "copy_gone", at(60)).await;

    // expect: those closed before the time, the earliest first
    assert_eq!(
        closed_before(bench, at(500)).await,
        listed(&["copy_mill", "copy_loom"])
    );
    // and: none closed exactly at the time
    assert_eq!(closed_before(bench, at(100)).await, listed(&[]));

    // when: the earliest is extended to stay open with no end
    opened(bench, "copy_mill", None, 2).await;

    // then: it is no longer told
    assert_eq!(closed_before(bench, at(500)).await, listed(&["copy_loom"]));
}

pub async fn a_deleted_copy_loses_every_part_and_none_heard_late_brings_it_back<W: Workbench>(
    bench: &W,
) {
    // given: a copy named and open
    named(bench, "copy_loom", "For Ada", 1).await;
    opened(bench, "copy_loom", Some(100), 1).await;

    // when: it is deleted
    gone(bench, "copy_loom", at(10)).await;

    // then: neither its name nor its opening is kept
    assert_eq!(name_of(bench, "copy_loom").await, None);
    assert_eq!(open_until(bench, "copy_loom").await, None);

    // when: a rename and an extension are heard late
    named(bench, "copy_loom", "For Bo", 3).await;
    opened(bench, "copy_loom", Some(200), 4).await;

    // then: neither brings the copy back
    assert_eq!(name_of(bench, "copy_loom").await, None);
    assert_eq!(open_until(bench, "copy_loom").await, None);
}

pub async fn a_deletion_heard_before_the_making_keeps_the_copy_away<W: Workbench>(bench: &W) {
    // given: a copy deleted before anything else was heard of it
    gone(bench, "copy_loom", at(10)).await;

    // when: its making is heard
    named(bench, "copy_loom", "For Ada", 1).await;
    opened(bench, "copy_loom", Some(100), 1).await;

    // then: it is not kept
    assert_eq!(name_of(bench, "copy_loom").await, None);
    assert_eq!(open_until(bench, "copy_loom").await, None);
}

pub async fn the_copies_deleted_are_told_among_those_asked_while_their_tombstones_last<
    W: Workbench,
>(
    bench: &W,
) {
    // given: two copies deleted and one still known
    gone(bench, "copy_loom", at(10)).await;
    gone(bench, "copy_mill", at(30)).await;
    named(bench, "copy_dyer", "For Cy", 1).await;

    // expect: the deleted ones are told among those asked
    assert_eq!(
        deleted_among(
            bench,
            &["copy_loom", "copy_mill", "copy_dyer", "copy_unheard"]
        )
        .await,
        copies(&["copy_loom", "copy_mill"])
    );
    assert!(is_deleted(bench, "copy_loom").await);
    assert!(!is_deleted(bench, "copy_dyer").await);

    // when: the older tombstone is forgotten
    assert_eq!(tombstones_forgotten(bench, at(20), 10).await, 1);

    // then: only the younger one is told
    assert_eq!(
        deleted_among(bench, &["copy_loom", "copy_mill"]).await,
        copies(&["copy_mill"])
    );
}

pub async fn a_copy_deleted_twice_keeps_the_tombstone_laid_first<W: Workbench>(bench: &W) {
    // given: a copy deleted, and its deletion heard again later
    gone(bench, "copy_mill", at(10)).await;
    gone(bench, "copy_mill", at(40)).await;

    // when: the tombstones laid before the second time are forgotten
    let forgotten = tombstones_forgotten(bench, at(20), 10).await;

    // then: its tombstone is forgotten, as it keeps the time it was first laid
    assert_eq!(forgotten, 1);
    assert!(!is_deleted(bench, "copy_mill").await);
}

pub async fn a_copy_whose_tombstone_is_forgotten_can_be_heard_again<W: Workbench>(bench: &W) {
    // given: a deleted copy whose tombstone is forgotten
    named(bench, "copy_loom", "For Ada", 1).await;
    gone(bench, "copy_loom", at(10)).await;
    tombstones_forgotten(bench, at(20), 10).await;

    // when: it is heard of again
    named(bench, "copy_loom", "For Ada", 1).await;
    opened(bench, "copy_loom", Some(100), 1).await;

    // then: it is kept from scratch
    assert_eq!(
        name_of(bench, "copy_loom").await.as_deref(),
        Some("For Ada")
    );
    assert_eq!(open_until(bench, "copy_loom").await, Some(Some(at(100))));
}

pub async fn a_transaction_reads_what_it_wrote_before_it_commits<W: Workbench>(bench: &W) {
    // given: a transaction that named and opened one copy and deleted another
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember_name(
            &mut transaction,
            "copy_loom",
            LOOM,
            "For Ada",
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");
    bench
        .store()
        .remember_opening(
            &mut transaction,
            "copy_loom",
            LOOM,
            Some(at(100)),
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");
    bench
        .store()
        .forget(&mut transaction, "copy_mill", at(10))
        .await
        .expect("forgetting should succeed");

    // expect: reading within it sees each part
    assert_eq!(
        bench
            .store()
            .name_of(Some(&mut transaction), "copy_loom")
            .await
            .expect("asking should succeed")
            .as_deref(),
        Some("For Ada")
    );
    assert_eq!(
        bench
            .store()
            .opening_of(Some(&mut transaction), "copy_loom")
            .await
            .expect("asking should succeed"),
        Some(opening(Some(100)))
    );
    assert_eq!(
        bench
            .store()
            .closed_before(Some(&mut transaction), at(200))
            .await
            .expect("asking should succeed"),
        listed(&["copy_loom"])
    );
    assert!(
        bench
            .store()
            .is_deleted(Some(&mut transaction), "copy_mill")
            .await
            .expect("asking should succeed")
    );
    finished(transaction).await;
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
        $crate::conformance_case!($workbench, the_openings_asked_for_are_those_heard);
        $crate::conformance_case!($workbench, the_names_asked_for_are_those_kept);
        $crate::conformance_case!(
            $workbench,
            an_opening_older_than_the_one_kept_is_passed_over
        );
        $crate::conformance_case!($workbench, a_name_older_than_the_one_kept_is_passed_over);
        $crate::conformance_case!($workbench, the_parts_heard_one_by_one_are_kept_apart);
        $crate::conformance_case!($workbench, a_name_heard_before_the_opening_waits_for_it);
        $crate::conformance_case!(
            $workbench,
            the_copies_closed_before_a_time_are_told_the_earliest_first
        );
        $crate::conformance_case!(
            $workbench,
            a_deleted_copy_loses_every_part_and_none_heard_late_brings_it_back
        );
        $crate::conformance_case!(
            $workbench,
            a_deletion_heard_before_the_making_keeps_the_copy_away
        );
        $crate::conformance_case!(
            $workbench,
            the_copies_deleted_are_told_among_those_asked_while_their_tombstones_last
        );
        $crate::conformance_case!(
            $workbench,
            a_copy_deleted_twice_keeps_the_tombstone_laid_first
        );
        $crate::conformance_case!(
            $workbench,
            a_copy_whose_tombstone_is_forgotten_can_be_heard_again
        );
        $crate::conformance_case!(
            $workbench,
            a_transaction_reads_what_it_wrote_before_it_commits
        );
    };
}
