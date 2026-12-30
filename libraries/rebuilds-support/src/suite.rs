use time::macros::datetime;
use transactions::Transactions;

use crate::{RebuildRuns, Run, StartedBy};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: RebuildRuns;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

async fn kept<W: Workbench>(bench: &W, run: &Run) {
    let kept_at = run_of(bench, &run.rebuild.list)
        .await
        .map(|kept| kept.rebuild.changes);
    assert!(
        kept_if_still(bench, run, kept_at).await,
        "a run nobody changed meanwhile is kept"
    );
}

async fn kept_if_still<W: Workbench>(bench: &W, run: &Run, kept_at: Option<u64>) -> bool {
    let mut transaction = bench
        .transactions()
        .begin()
        .await
        .expect("beginning should succeed");
    let kept = bench
        .store()
        .keep(&mut transaction, run, kept_at)
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    kept
}

async fn run_of<W: Workbench>(bench: &W, list: &str) -> Option<Run> {
    bench
        .store()
        .run_of(list)
        .await
        .expect("reading should succeed")
}

fn a_run_going_on() -> Run {
    let mut run = Run::never("scene-catalog", &["catalogue-scene"], "scenes", 2);
    run.start(
        StartedBy::Operator {
            account: "account_1".to_owned(),
        },
        40,
        datetime!(2026-12-30 10:00 UTC),
    );
    run.moved_on(&["scene_a".to_owned()], datetime!(2026-12-30 10:01 UTC));
    run.failed("scene_a");

    run
}

pub async fn a_run_is_kept_whole<W: Workbench>(bench: &W) {
    // given: a run going on, with a failure
    let run = a_run_going_on();

    // when: it is kept
    kept(bench, &run).await;

    // then: it is read back whole
    assert_eq!(run_of(bench, "scene-catalog").await, Some(run));
}

pub async fn a_run_kept_again_replaces_the_one_before<W: Workbench>(bench: &W) {
    // given: a run kept
    let mut run = a_run_going_on();
    kept(bench, &run).await;

    // when: it is kept again, finished
    run.finish(datetime!(2026-12-30 10:05 UTC));
    kept(bench, &run).await;

    // then: only the newer is read
    assert_eq!(run_of(bench, "scene-catalog").await, Some(run));
}

pub async fn a_list_never_kept_has_no_run<W: Workbench>(bench: &W) {
    // given: the run of another list
    kept(bench, &a_run_going_on()).await;

    // expect: a list never kept has none
    assert_eq!(run_of(bench, "idea-catalog").await, None);
}

pub async fn a_run_kept_in_a_dropped_transaction_is_gone<W: Workbench>(bench: &W) {
    // given: a run kept in a transaction
    let mut transaction = bench
        .transactions()
        .begin()
        .await
        .expect("beginning should succeed");
    bench
        .store()
        .keep(&mut transaction, &a_run_going_on(), None)
        .await
        .expect("keeping should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: the run is not kept
    assert_eq!(run_of(bench, "scene-catalog").await, None);
}

pub async fn a_run_changed_meanwhile_is_not_overwritten<W: Workbench>(bench: &W) {
    // given: a run kept, changed once
    let mut run = a_run_going_on();
    run.count_change(datetime!(2026-12-30 10:01 UTC));
    kept(bench, &run).await;
    let read_at = Some(run.rebuild.changes);
    // and: kept again meanwhile, changed anew, as by an operator starting it
    let mut meanwhile = run.clone();
    meanwhile.rebuild.done = 0;
    meanwhile.count_change(datetime!(2026-12-30 10:02 UTC));
    kept(bench, &meanwhile).await;

    // when: the run as it was read is kept
    run.rebuild.done = 99;
    let was_kept = kept_if_still(bench, &run, read_at).await;

    // then: it is not kept, and what was kept meanwhile stands
    assert!(!was_kept);
    assert_eq!(run_of(bench, "scene-catalog").await, Some(meanwhile));
}

pub async fn a_first_run_is_not_kept_over_one_kept_meanwhile<W: Workbench>(bench: &W) {
    // given: a run kept by somebody else since the list was read without one
    let meanwhile = a_run_going_on();
    kept(bench, &meanwhile).await;

    // when: a first run is kept for the same list
    let first = Run::never("scene-catalog", &["catalogue-scene"], "scenes", 2);
    let was_kept = kept_if_still(bench, &first, None).await;

    // then: it is not kept
    assert!(!was_kept);
    assert_eq!(run_of(bench, "scene-catalog").await, Some(meanwhile));
}

#[macro_export]
macro_rules! conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test(flavor = "multi_thread")]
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
        $crate::conformance_case!($workbench, a_run_is_kept_whole);
        $crate::conformance_case!($workbench, a_run_kept_again_replaces_the_one_before);
        $crate::conformance_case!($workbench, a_list_never_kept_has_no_run);
        $crate::conformance_case!($workbench, a_run_kept_in_a_dropped_transaction_is_gone);
        $crate::conformance_case!($workbench, a_run_changed_meanwhile_is_not_overwritten);
        $crate::conformance_case!($workbench, a_first_run_is_not_kept_over_one_kept_meanwhile);
    };
}
