use std::collections::{HashMap, HashSet};

use eventsourcing::Version;
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

use crate::{KnownProjects, ProjectNames, ProjectTrash};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: KnownProjects + ProjectNames + ProjectTrash;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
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

async fn named<W: Workbench>(bench: &W, project: &str, name: &str, version: u64) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember_name(&mut transaction, project, name, Version::of(version))
        .await
        .expect("remembering should succeed");
    finished(transaction).await;
}

async fn trashed<W: Workbench>(bench: &W, project: &str, in_the_trash: bool, version: u64) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember_trash(
            &mut transaction,
            project,
            in_the_trash,
            Version::of(version),
        )
        .await
        .expect("remembering should succeed");
    finished(transaction).await;
}

async fn gone<W: Workbench>(bench: &W, project: &str, laid: OffsetDateTime) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget(&mut transaction, project, laid)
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

async fn names_of<W: Workbench>(bench: &W, projects: &[&str]) -> HashMap<String, String> {
    bench
        .store()
        .names_of(None, projects)
        .await
        .expect("asking should succeed")
}

async fn name_of<W: Workbench>(bench: &W, project: &str) -> Option<String> {
    bench
        .store()
        .name_of(None, project)
        .await
        .expect("asking should succeed")
}

async fn in_the_trash_among<W: Workbench>(bench: &W, projects: &[&str]) -> HashSet<String> {
    bench
        .store()
        .in_the_trash_among(None, projects)
        .await
        .expect("asking should succeed")
}

async fn is_in_the_trash<W: Workbench>(bench: &W, project: &str) -> bool {
    bench
        .store()
        .is_in_the_trash(None, project)
        .await
        .expect("asking should succeed")
}

async fn deleted_among<W: Workbench>(bench: &W, projects: &[&str]) -> HashSet<String> {
    bench
        .store()
        .deleted_among(None, projects)
        .await
        .expect("asking should succeed")
}

async fn is_deleted<W: Workbench>(bench: &W, project: &str) -> bool {
    bench
        .store()
        .is_deleted(None, project)
        .await
        .expect("asking should succeed")
}

fn names(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(project, name)| ((*project).to_owned(), (*name).to_owned()))
        .collect()
}

fn projects(listed: &[&str]) -> HashSet<String> {
    listed.iter().map(|project| (*project).to_owned()).collect()
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone<W: Workbench>(bench: &W) {
    // given: a name kept
    named(bench, "project_loom", "The Loom", 1).await;

    // when: in a transaction that is dropped, another project is named and trashed and the first forgotten
    {
        let mut transaction = begun(bench).await;
        bench
            .store()
            .remember_name(&mut transaction, "project_mill", "The Mill", Version::of(1))
            .await
            .expect("remembering should succeed");
        bench
            .store()
            .remember_trash(&mut transaction, "project_mill", true, Version::of(2))
            .await
            .expect("remembering should succeed");
        bench
            .store()
            .forget(&mut transaction, "project_loom", at(10))
            .await
            .expect("forgetting should succeed");
    }

    // then: only what was there before stands
    assert_eq!(
        names_of(bench, &["project_loom", "project_mill"]).await,
        names(&[("project_loom", "The Loom")])
    );
    // and: nothing is in the trash, and nothing was deleted
    assert!(!is_in_the_trash(bench, "project_mill").await);
    assert!(!is_deleted(bench, "project_loom").await);
}

pub async fn the_names_asked_for_are_those_kept<W: Workbench>(bench: &W) {
    // given: three names kept
    for (project, name) in [
        ("project_loom", "The Loom"),
        ("project_mill", "The Mill"),
        ("project_dyer", "The Dyer"),
    ] {
        named(bench, project, name, 1).await;
    }

    // expect: the names of those asked for that are kept, and none for a project never heard of
    assert_eq!(
        names_of(bench, &["project_loom", "project_mill", "project_unheard"]).await,
        names(&[("project_loom", "The Loom"), ("project_mill", "The Mill")])
    );
    // and: one name asked for alone, or none for a project never heard of
    assert_eq!(
        name_of(bench, "project_dyer").await.as_deref(),
        Some("The Dyer")
    );
    assert_eq!(name_of(bench, "project_unheard").await, None);
    // and: none for no project asked for
    assert_eq!(names_of(bench, &[]).await, names(&[]));
}

pub async fn a_name_older_than_the_one_kept_is_passed_over<W: Workbench>(bench: &W) {
    // given: a project renamed at its third version
    named(bench, "project_loom", "The Great Loom", 3).await;

    // when: its name from the second version is heard late, and then the same version again
    named(bench, "project_loom", "The Loom", 2).await;
    named(bench, "project_loom", "The Other Loom", 3).await;

    // then: the newest name heard first is kept
    assert_eq!(
        name_of(bench, "project_loom").await.as_deref(),
        Some("The Great Loom")
    );

    // when: a newer name is heard
    named(bench, "project_loom", "The Last Loom", 4).await;

    // then: it is kept
    assert_eq!(
        name_of(bench, "project_loom").await.as_deref(),
        Some("The Last Loom")
    );
}

pub async fn a_trash_state_older_than_the_one_kept_is_passed_over<W: Workbench>(bench: &W) {
    // given: a project restored from the trash at its third version
    trashed(bench, "project_loom", false, 3).await;

    // when: its trashing at the second version is heard late, and then the same version again
    trashed(bench, "project_loom", true, 2).await;
    trashed(bench, "project_loom", true, 3).await;

    // then: it stays out of the trash
    assert!(!is_in_the_trash(bench, "project_loom").await);

    // when: it is trashed again at a newer version
    trashed(bench, "project_loom", true, 4).await;

    // then: it is in the trash
    assert!(is_in_the_trash(bench, "project_loom").await);
}

pub async fn the_projects_in_the_trash_are_told_among_those_asked<W: Workbench>(bench: &W) {
    // given: one project in the trash, one restored and one only named
    trashed(bench, "project_loom", true, 2).await;
    trashed(bench, "project_mill", true, 2).await;
    trashed(bench, "project_mill", false, 3).await;
    named(bench, "project_dyer", "The Dyer", 1).await;

    // expect: only the one in the trash is told, and no project never heard of
    assert_eq!(
        in_the_trash_among(
            bench,
            &[
                "project_loom",
                "project_mill",
                "project_dyer",
                "project_unheard"
            ]
        )
        .await,
        projects(&["project_loom"])
    );
    // and: none for no project asked for
    assert_eq!(in_the_trash_among(bench, &[]).await, projects(&[]));
}

pub async fn the_parts_heard_one_by_one_are_kept_apart<W: Workbench>(bench: &W) {
    // given: a project heard in the trash at a newer version than its name
    named(bench, "project_loom", "The Loom", 1).await;
    trashed(bench, "project_loom", true, 5).await;

    // when: its name is heard at a version between them
    named(bench, "project_loom", "The Great Loom", 3).await;

    // then: the name is kept, as no newer name was heard
    assert_eq!(
        name_of(bench, "project_loom").await.as_deref(),
        Some("The Great Loom")
    );
    // and: it stays in the trash
    assert!(is_in_the_trash(bench, "project_loom").await);

    // when: another project is heard in the trash only
    trashed(bench, "project_mill", true, 2).await;

    // then: it has no name
    assert_eq!(name_of(bench, "project_mill").await, None);
}

pub async fn a_deleted_project_loses_every_part_and_none_heard_late_brings_it_back<W: Workbench>(
    bench: &W,
) {
    // given: a project named and in the trash
    named(bench, "project_loom", "The Loom", 1).await;
    trashed(bench, "project_loom", true, 2).await;

    // when: it is deleted
    gone(bench, "project_loom", at(10)).await;

    // then: neither its name nor its trash state is kept
    assert_eq!(name_of(bench, "project_loom").await, None);
    assert!(!is_in_the_trash(bench, "project_loom").await);

    // when: a rename and a trashing are heard late
    named(bench, "project_loom", "The Great Loom", 3).await;
    trashed(bench, "project_loom", true, 4).await;

    // then: neither brings the project back
    assert_eq!(name_of(bench, "project_loom").await, None);
    assert!(!is_in_the_trash(bench, "project_loom").await);
}

pub async fn a_deletion_heard_before_the_start_keeps_the_project_away<W: Workbench>(bench: &W) {
    // given: a project deleted before anything else was heard of it
    gone(bench, "project_loom", at(10)).await;

    // when: its start is heard
    named(bench, "project_loom", "The Loom", 1).await;

    // then: it is not kept
    assert_eq!(name_of(bench, "project_loom").await, None);
}

pub async fn the_projects_deleted_are_told_among_those_asked_while_their_tombstones_last<
    W: Workbench,
>(
    bench: &W,
) {
    // given: two projects deleted and one still known
    gone(bench, "project_loom", at(10)).await;
    gone(bench, "project_mill", at(30)).await;
    named(bench, "project_dyer", "The Dyer", 1).await;

    // expect: the deleted ones are told among those asked
    assert_eq!(
        deleted_among(
            bench,
            &[
                "project_loom",
                "project_mill",
                "project_dyer",
                "project_unheard"
            ]
        )
        .await,
        projects(&["project_loom", "project_mill"])
    );
    assert!(is_deleted(bench, "project_loom").await);
    assert!(!is_deleted(bench, "project_dyer").await);

    // when: the older tombstone is forgotten
    assert_eq!(tombstones_forgotten(bench, at(20), 10).await, 1);

    // then: only the younger one is told
    assert_eq!(
        deleted_among(bench, &["project_loom", "project_mill"]).await,
        projects(&["project_mill"])
    );
}

pub async fn old_tombstones_are_forgotten_oldest_first_and_no_more_than_asked<W: Workbench>(
    bench: &W,
) {
    // given: three projects deleted at different times, one deleted twice
    gone(bench, "project_loom", at(30)).await;
    gone(bench, "project_mill", at(10)).await;
    gone(bench, "project_dyer", at(20)).await;
    gone(bench, "project_mill", at(40)).await;

    // when: at most one tombstone laid before the newest is forgotten
    let forgotten = tombstones_forgotten(bench, at(30), 1).await;

    // then: only the oldest is forgotten, as a tombstone keeps the time it was first laid
    assert_eq!(forgotten, 1);
    assert_eq!(
        deleted_among(bench, &["project_loom", "project_mill", "project_dyer"]).await,
        projects(&["project_loom", "project_dyer"])
    );

    // when: every tombstone laid before the newest is forgotten
    let forgotten = tombstones_forgotten(bench, at(30), 10).await;

    // then: the one at that time stays
    assert_eq!(forgotten, 1);
    assert_eq!(
        deleted_among(bench, &["project_loom", "project_mill", "project_dyer"]).await,
        projects(&["project_loom"])
    );
}

pub async fn a_project_whose_tombstone_is_forgotten_can_be_heard_again<W: Workbench>(bench: &W) {
    // given: a deleted project whose tombstone is forgotten
    named(bench, "project_loom", "The Loom", 1).await;
    gone(bench, "project_loom", at(10)).await;
    tombstones_forgotten(bench, at(20), 10).await;

    // when: it is heard of again
    named(bench, "project_loom", "The Loom", 1).await;

    // then: it is kept from scratch
    assert_eq!(
        name_of(bench, "project_loom").await.as_deref(),
        Some("The Loom")
    );
}

pub async fn a_transaction_reads_what_it_wrote_before_it_commits<W: Workbench>(bench: &W) {
    // given: a transaction that named one project, trashed it and deleted another
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember_name(&mut transaction, "project_loom", "The Loom", Version::of(1))
        .await
        .expect("remembering should succeed");
    bench
        .store()
        .remember_trash(&mut transaction, "project_loom", true, Version::of(2))
        .await
        .expect("remembering should succeed");
    bench
        .store()
        .forget(&mut transaction, "project_mill", at(10))
        .await
        .expect("forgetting should succeed");

    // expect: reading within it sees each part
    assert_eq!(
        bench
            .store()
            .name_of(Some(&mut transaction), "project_loom")
            .await
            .expect("asking should succeed")
            .as_deref(),
        Some("The Loom")
    );
    assert!(
        bench
            .store()
            .is_in_the_trash(Some(&mut transaction), "project_loom")
            .await
            .expect("asking should succeed")
    );
    assert!(
        bench
            .store()
            .is_deleted(Some(&mut transaction), "project_mill")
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
        $crate::conformance_case!($workbench, the_names_asked_for_are_those_kept);
        $crate::conformance_case!($workbench, a_name_older_than_the_one_kept_is_passed_over);
        $crate::conformance_case!(
            $workbench,
            a_trash_state_older_than_the_one_kept_is_passed_over
        );
        $crate::conformance_case!(
            $workbench,
            the_projects_in_the_trash_are_told_among_those_asked
        );
        $crate::conformance_case!($workbench, the_parts_heard_one_by_one_are_kept_apart);
        $crate::conformance_case!(
            $workbench,
            a_deleted_project_loses_every_part_and_none_heard_late_brings_it_back
        );
        $crate::conformance_case!(
            $workbench,
            a_deletion_heard_before_the_start_keeps_the_project_away
        );
        $crate::conformance_case!(
            $workbench,
            the_projects_deleted_are_told_among_those_asked_while_their_tombstones_last
        );
        $crate::conformance_case!(
            $workbench,
            old_tombstones_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::conformance_case!(
            $workbench,
            a_project_whose_tombstone_is_forgotten_can_be_heard_again
        );
        $crate::conformance_case!(
            $workbench,
            a_transaction_reads_what_it_wrote_before_it_commits
        );
    };
}
