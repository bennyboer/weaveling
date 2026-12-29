use std::collections::HashSet;

use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::KnownTrash;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: KnownTrash;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn tombstones(&self) -> &dyn Tombstones;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

async fn begun<W: Workbench>(bench: &W) -> Transaction {
    bench
        .transactions()
        .begin()
        .await
        .expect("beginning should succeed")
}

async fn noted<W: Workbench>(bench: &W, id: &str, in_the_trash: bool, version: u64) -> bool {
    let mut transaction = begun(bench).await;
    let noted = bench
        .store()
        .note(&mut transaction, "scene", id, in_the_trash, version)
        .await
        .expect("noting should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    noted
}

async fn in_the_trash<W: Workbench>(bench: &W, kind: &str, ids: &[&str]) -> HashSet<String> {
    bench
        .store()
        .in_the_trash_among(None, kind, ids)
        .await
        .expect("asking should succeed")
}

fn named(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

pub async fn the_things_in_the_trash_are_told_among_those_asked_of_their_kind<W: Workbench>(
    bench: &W,
) {
    // given: two scenes in the trash and one restored
    noted(bench, "scene_1", true, 3).await;
    noted(bench, "scene_2", true, 2).await;
    noted(bench, "scene_3", true, 2).await;
    noted(bench, "scene_3", false, 3).await;

    // when: three scenes are asked about, among them one in the trash
    let found = in_the_trash(bench, "scene", &["scene_1", "scene_3", "scene_4"]).await;

    // then: only the one in the trash asked about is told
    assert_eq!(found, named(&["scene_1"]));
    // and: none of another kind is
    assert!(in_the_trash(bench, "idea", &["scene_1"]).await.is_empty());
}

pub async fn a_late_message_does_not_undo_a_newer_one<W: Workbench>(bench: &W) {
    // given: a scene restored at a version
    assert!(noted(bench, "scene_1", false, 4).await);

    // when: its trashing told at an older version arrives, and one told at the same version
    let older = noted(bench, "scene_1", true, 3).await;
    let same = noted(bench, "scene_1", true, 4).await;

    // then: neither is noted
    assert!(
        !older && !same,
        "the thing's version tells which was told last"
    );
    // and: it does not lie in the trash
    assert!(in_the_trash(bench, "scene", &["scene_1"]).await.is_empty());
}

pub async fn a_thing_gone_for_good_is_noted_no_more<W: Workbench>(bench: &W) {
    // given: a scene in the trash, then forgotten and its tombstone laid
    noted(bench, "scene_1", true, 3).await;
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget(&mut transaction, "scene", "scene_1")
        .await
        .expect("forgetting should succeed");
    bench
        .tombstones()
        .lay(&mut transaction, "scene", "scene_1", clock::at(10_000))
        .await
        .expect("laying should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: a trashing of it arrives late
    let late = noted(bench, "scene_1", true, 5).await;

    // then: it is not noted
    assert!(!late);
    // and: it does not lie in the trash
    assert!(in_the_trash(bench, "scene", &["scene_1"]).await.is_empty());
}

pub async fn what_was_noted_in_a_transaction_that_is_dropped_is_gone<W: Workbench>(bench: &W) {
    // given: a scene in the trash
    noted(bench, "scene_kept", true, 1).await;

    // when: in a transaction that is dropped, another is noted and the first forgotten
    {
        let mut transaction = begun(bench).await;
        bench
            .store()
            .note(&mut transaction, "scene", "scene_dropped", true, 1)
            .await
            .expect("noting should succeed");
        bench
            .store()
            .forget(&mut transaction, "scene", "scene_kept")
            .await
            .expect("forgetting should succeed");
    }

    // then: only the first lies in the trash
    assert_eq!(
        in_the_trash(bench, "scene", &["scene_kept", "scene_dropped"]).await,
        named(&["scene_kept"])
    );
}

pub async fn a_read_in_the_transaction_sees_what_it_noted<W: Workbench>(bench: &W) {
    // given: a transaction that noted a scene in the trash
    let mut transaction = begun(bench).await;
    bench
        .store()
        .note(&mut transaction, "scene", "scene_1", true, 1)
        .await
        .expect("noting should succeed");

    // when: it asks what lies in the trash
    let found = bench
        .store()
        .in_the_trash_among(Some(&mut transaction), "scene", &["scene_1"])
        .await
        .expect("asking should succeed");

    // then: it sees the scene
    assert_eq!(found, named(&["scene_1"]));
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

#[macro_export]
#[doc(hidden)]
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
#[doc(hidden)]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::conformance_case!(
            $workbench,
            the_things_in_the_trash_are_told_among_those_asked_of_their_kind
        );
        $crate::conformance_case!($workbench, a_late_message_does_not_undo_a_newer_one);
        $crate::conformance_case!($workbench, a_thing_gone_for_good_is_noted_no_more);
        $crate::conformance_case!(
            $workbench,
            what_was_noted_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::conformance_case!($workbench, a_read_in_the_transaction_sees_what_it_noted);
    };
}
