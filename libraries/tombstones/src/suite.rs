use std::collections::HashSet;

use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::Tombstones;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: Tombstones;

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

async fn laid<W: Workbench>(bench: &W, kind: &str, id: &str, at: OffsetDateTime) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .lay(&mut transaction, kind, id, at)
        .await
        .expect("laying should succeed");
    finished(transaction).await;
}

async fn laid_among<W: Workbench>(bench: &W, kind: &str, ids: &[&str]) -> HashSet<String> {
    bench
        .store()
        .laid_among(None, kind, ids)
        .await
        .expect("asking should succeed")
}

async fn is_laid<W: Workbench>(bench: &W, kind: &str, id: &str) -> bool {
    bench
        .store()
        .is_laid(None, kind, id)
        .await
        .expect("asking should succeed")
}

async fn forgotten_before<W: Workbench>(bench: &W, before: OffsetDateTime, at_most: u64) -> u64 {
    let mut transaction = begun(bench).await;
    let forgotten = bench
        .store()
        .forget_laid_before(&mut transaction, before, at_most)
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;

    forgotten
}

fn ids(listed: &[&str]) -> HashSet<String> {
    listed.iter().map(|id| (*id).to_owned()).collect()
}

pub async fn the_tombstones_laid_are_told_among_those_asked_of_their_kind<W: Workbench>(bench: &W) {
    // given: two ideas and a scene that died
    laid(bench, "idea", "idea_loom", at(10)).await;
    laid(bench, "idea", "idea_mill", at(20)).await;
    laid(bench, "scene", "scene_dyer", at(30)).await;

    // expect: the ideas asked for whose tombstone is laid, and none for one never laid
    assert_eq!(
        laid_among(bench, "idea", &["idea_loom", "idea_mill", "idea_unheard"]).await,
        ids(&["idea_loom", "idea_mill"])
    );
    // and: one asked for alone
    assert!(is_laid(bench, "scene", "scene_dyer").await);
    assert!(!is_laid(bench, "scene", "scene_unheard").await);
    // and: none for no id asked for
    assert_eq!(laid_among(bench, "idea", &[]).await, ids(&[]));
}

pub async fn a_tombstone_is_of_its_kind_only<W: Workbench>(bench: &W) {
    // given: an idea that died, with an id a scene also goes by
    laid(bench, "idea", "piece_1", at(10)).await;

    // expect: it is laid for the idea, not for the scene
    assert!(is_laid(bench, "idea", "piece_1").await);
    assert!(!is_laid(bench, "scene", "piece_1").await);
}

pub async fn a_tombstone_laid_twice_keeps_its_first_time<W: Workbench>(bench: &W) {
    // given: a tombstone laid, and laid again later
    laid(bench, "idea", "idea_loom", at(10)).await;
    laid(bench, "idea", "idea_loom", at(40)).await;

    // when: what was laid before the second time is forgotten
    let forgotten = forgotten_before(bench, at(20), 10).await;

    // then: it is forgotten, as it keeps the time it was first laid
    assert_eq!(forgotten, 1);
    assert!(!is_laid(bench, "idea", "idea_loom").await);
}

async fn laid_again<W: Workbench>(bench: &W, kind: &str, id: &str, at: OffsetDateTime) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .lay_again(&mut transaction, kind, id, at)
        .await
        .expect("laying again should succeed");
    finished(transaction).await;
}

pub async fn a_tombstone_laid_again_keeps_the_later_time<W: Workbench>(bench: &W) {
    // given: a guest forgotten, and forgotten again later
    laid_again(bench, "guest", "guest_ada", at(10)).await;
    laid_again(bench, "guest", "guest_ada", at(40)).await;
    // and: one forgotten late, and then told of an earlier forgetting
    laid_again(bench, "guest", "guest_bo", at(40)).await;
    laid_again(bench, "guest", "guest_bo", at(10)).await;
    // and: one never forgotten before
    laid_again(bench, "guest", "guest_cy", at(10)).await;

    // when: what was laid before the later time is forgotten
    let forgotten = forgotten_before(bench, at(20), 10).await;

    // then: only the one laid once is forgotten, the others keep the later time
    assert_eq!(forgotten, 1);
    assert_eq!(
        laid_among(bench, "guest", &["guest_ada", "guest_bo", "guest_cy"]).await,
        ids(&["guest_ada", "guest_bo"])
    );
}

pub async fn a_tombstone_tells_when_it_was_laid<W: Workbench>(bench: &W) {
    // given: a guest forgotten, and forgotten again later
    laid_again(bench, "guest", "guest_ada", at(10)).await;
    laid_again(bench, "guest", "guest_ada", at(40)).await;

    // expect: it tells the later time
    assert_eq!(
        bench
            .store()
            .laid_at(None, "guest", "guest_ada")
            .await
            .expect("asking should succeed"),
        Some(at(40))
    );
    // and: none for one of another kind, or never laid
    assert_eq!(
        bench
            .store()
            .laid_at(None, "scene", "guest_ada")
            .await
            .expect("asking should succeed"),
        None
    );
    assert_eq!(
        bench
            .store()
            .laid_at(None, "guest", "guest_bo")
            .await
            .expect("asking should succeed"),
        None
    );
}

pub async fn old_tombstones_of_every_kind_are_forgotten_oldest_first_and_no_more_than_asked<
    W: Workbench,
>(
    bench: &W,
) {
    // given: tombstones of two kinds laid at different times
    laid(bench, "idea", "idea_loom", at(30)).await;
    laid(bench, "scene", "scene_mill", at(10)).await;
    laid(bench, "idea", "idea_dyer", at(20)).await;

    // when: at most one laid before the newest is forgotten
    let forgotten = forgotten_before(bench, at(30), 1).await;

    // then: only the oldest is forgotten, whatever its kind
    assert_eq!(forgotten, 1);
    assert!(!is_laid(bench, "scene", "scene_mill").await);
    assert_eq!(
        laid_among(bench, "idea", &["idea_loom", "idea_dyer"]).await,
        ids(&["idea_loom", "idea_dyer"])
    );

    // when: every one laid before the newest is forgotten
    let forgotten = forgotten_before(bench, at(30), 10).await;

    // then: the one laid at that time stays
    assert_eq!(forgotten, 1);
    assert_eq!(
        laid_among(bench, "idea", &["idea_loom", "idea_dyer"]).await,
        ids(&["idea_loom"])
    );
}

pub async fn what_was_laid_in_a_transaction_that_is_dropped_is_gone<W: Workbench>(bench: &W) {
    // given: a tombstone laid
    laid(bench, "idea", "idea_loom", at(10)).await;

    // when: in a transaction that is dropped, another is laid and the first forgotten
    {
        let mut transaction = begun(bench).await;
        bench
            .store()
            .lay(&mut transaction, "idea", "idea_mill", at(20))
            .await
            .expect("laying should succeed");
        bench
            .store()
            .forget_laid_before(&mut transaction, at(30), 10)
            .await
            .expect("forgetting should succeed");
    }

    // then: only what was there before stands
    assert_eq!(
        laid_among(bench, "idea", &["idea_loom", "idea_mill"]).await,
        ids(&["idea_loom"])
    );
}

pub async fn a_transaction_reads_what_it_laid_before_it_commits<W: Workbench>(bench: &W) {
    // given: a transaction that laid a tombstone
    let mut transaction = begun(bench).await;
    bench
        .store()
        .lay(&mut transaction, "idea", "idea_loom", at(10))
        .await
        .expect("laying should succeed");

    // expect: reading within it finds the tombstone
    assert!(
        bench
            .store()
            .is_laid(Some(&mut transaction), "idea", "idea_loom")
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
            the_tombstones_laid_are_told_among_those_asked_of_their_kind
        );
        $crate::conformance_case!($workbench, a_tombstone_is_of_its_kind_only);
        $crate::conformance_case!($workbench, a_tombstone_laid_twice_keeps_its_first_time);
        $crate::conformance_case!($workbench, a_tombstone_laid_again_keeps_the_later_time);
        $crate::conformance_case!($workbench, a_tombstone_tells_when_it_was_laid);
        $crate::conformance_case!(
            $workbench,
            old_tombstones_of_every_kind_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::conformance_case!(
            $workbench,
            what_was_laid_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::conformance_case!(
            $workbench,
            a_transaction_reads_what_it_laid_before_it_commits
        );
    };
}
