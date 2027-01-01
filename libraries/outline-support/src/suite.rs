use eventsourcing::Version;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::{KnownOutlines, OutlinedSection};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: KnownOutlines;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn tombstones(&self) -> &dyn Tombstones;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

const LOOM: &str = "project_loom";

fn section(id: &str, depth: u8, title: Option<&str>, scenes: &[&str]) -> OutlinedSection {
    OutlinedSection {
        section: id.to_owned(),
        depth,
        title: title.map(str::to_owned),
        scenes: scenes.iter().map(|scene| (*scene).to_owned()).collect(),
    }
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

async fn kept<W: Workbench>(
    bench: &W,
    project: &str,
    sections: &[OutlinedSection],
    version: u64,
) -> bool {
    let mut transaction = begun(bench).await;
    let kept = bench
        .store()
        .remember(&mut transaction, project, sections, Version::of(version))
        .await
        .expect("remembering should succeed");
    finished(transaction).await;

    kept
}

async fn forgotten<W: Workbench>(bench: &W, project: &str, at: OffsetDateTime) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget(&mut transaction, project, at)
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;
}

async fn sections_of<W: Workbench>(bench: &W, project: &str) -> Option<Vec<OutlinedSection>> {
    bench
        .store()
        .sections_of(None, project)
        .await
        .expect("asking should succeed")
}

pub async fn the_sections_told_are_kept_in_reading_order_each_as_deep_and_titled_as_told<
    W: Workbench,
>(
    bench: &W,
) {
    // given: a book with a chapter holding two scenes, and a second book without a title
    let sections = [
        section("section_book", 0, Some("The harbour"), &[]),
        section(
            "section_chapter",
            1,
            Some("The market"),
            &["scene_stalls", "scene_fish"],
        ),
        section("section_second", 0, None, &["scene_evening"]),
    ];

    // when: they are kept
    let was_kept = kept(bench, LOOM, &sections, 1).await;

    // then: they read back as told, and nothing is known of another work
    assert!(was_kept);
    assert_eq!(sections_of(bench, LOOM).await, Some(sections.to_vec()));
    assert_eq!(sections_of(bench, "project_other").await, None);
}

pub async fn a_newer_outline_replaces_the_one_kept_and_an_older_one_is_passed_over<W: Workbench>(
    bench: &W,
) {
    // given: the outline kept at version 2
    let second = [section("section_second", 0, None, &["scene_two"])];
    kept(bench, LOOM, &second, 2).await;

    // when: the outline at version 1 is heard late, then the one at 3
    let older_kept = kept(
        bench,
        LOOM,
        &[section("section_first", 0, None, &["scene_one"])],
        1,
    )
    .await;
    let third = [section("section_third", 0, None, &[])];
    let newer_kept = kept(bench, LOOM, &third, 3).await;

    // then: the older one changed nothing, the newer one replaced it
    assert!(!older_kept);
    assert!(newer_kept);
    assert_eq!(sections_of(bench, LOOM).await, Some(third.to_vec()));
}

pub async fn an_outline_told_again_at_the_version_kept_is_not_kept_again<W: Workbench>(bench: &W) {
    // given: the outline kept at version 4
    let sections = [section("section_book", 0, None, &["scene_one"])];
    kept(bench, LOOM, &sections, 4).await;

    // when: it is told again at the same version
    let again = kept(bench, LOOM, &[], 4).await;

    // then: nothing changed
    assert!(!again);
    assert_eq!(sections_of(bench, LOOM).await, Some(sections.to_vec()));
}

pub async fn a_forgotten_outline_is_gone_and_none_heard_late_brings_it_back<W: Workbench>(
    bench: &W,
) {
    // given: the loom's outline kept
    kept(bench, LOOM, &[section("section_book", 0, None, &[])], 1).await;

    // when: it is forgotten, and an outline of a newer version is heard afterwards
    forgotten(bench, LOOM, clock::at(1_000)).await;
    let late = kept(bench, LOOM, &[section("section_late", 0, None, &[])], 9).await;

    // then: nothing is kept of it, and the tombstone was laid when it was forgotten
    assert!(!late);
    assert_eq!(sections_of(bench, LOOM).await, None);
    assert!(
        bench
            .tombstones()
            .is_laid(None, crate::TOMBSTONE_KIND, LOOM)
            .await
            .expect("asking should succeed")
    );
}

pub async fn an_outline_forgotten_before_it_was_heard_stays_away<W: Workbench>(bench: &W) {
    // given: the loom's outline forgotten before any was heard
    forgotten(bench, LOOM, clock::at(1_000)).await;

    // when: its outline is heard
    let heard = kept(bench, LOOM, &[section("section_book", 0, None, &[])], 1).await;

    // then: it is not kept
    assert!(!heard);
    assert_eq!(sections_of(bench, LOOM).await, None);
}

pub async fn an_outline_whose_tombstone_is_forgotten_can_be_heard_again<W: Workbench>(bench: &W) {
    // given: the loom's outline forgotten, and its tombstone forgotten later
    forgotten(bench, LOOM, clock::at(1_000)).await;
    let mut transaction = begun(bench).await;
    bench
        .tombstones()
        .forget_laid_before(&mut transaction, clock::at(2_000), 100)
        .await
        .expect("forgetting old tombstones should succeed");
    finished(transaction).await;

    // when: its outline is heard
    let sections = [section("section_book", 0, None, &[])];
    let heard = kept(bench, LOOM, &sections, 1).await;

    // then: it is kept again
    assert!(heard);
    assert_eq!(sections_of(bench, LOOM).await, Some(sections.to_vec()));
}

pub async fn a_transaction_reads_what_it_wrote_before_it_commits<W: Workbench>(bench: &W) {
    // given: an outline kept in a transaction not yet finished
    let sections = [section("section_book", 0, None, &["scene_one"])];
    let mut transaction = begun(bench).await;
    bench
        .store()
        .remember(&mut transaction, LOOM, &sections, Version::of(1))
        .await
        .expect("remembering should succeed");

    // when: the transaction reads the work's sections
    let read = bench
        .store()
        .sections_of(Some(&mut transaction), LOOM)
        .await
        .expect("asking should succeed");

    // then: it sees them
    assert_eq!(read, Some(sections.to_vec()));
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
            the_sections_told_are_kept_in_reading_order_each_as_deep_and_titled_as_told
        );
        $crate::conformance_case!(
            $workbench,
            a_newer_outline_replaces_the_one_kept_and_an_older_one_is_passed_over
        );
        $crate::conformance_case!(
            $workbench,
            an_outline_told_again_at_the_version_kept_is_not_kept_again
        );
        $crate::conformance_case!(
            $workbench,
            a_forgotten_outline_is_gone_and_none_heard_late_brings_it_back
        );
        $crate::conformance_case!(
            $workbench,
            an_outline_forgotten_before_it_was_heard_stays_away
        );
        $crate::conformance_case!(
            $workbench,
            an_outline_whose_tombstone_is_forgotten_can_be_heard_again
        );
        $crate::conformance_case!(
            $workbench,
            a_transaction_reads_what_it_wrote_before_it_commits
        );
    };
}
