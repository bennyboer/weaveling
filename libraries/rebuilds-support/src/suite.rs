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
    let mut transaction = bench
        .transactions()
        .begin()
        .await
        .expect("beginning should succeed");
    bench
        .store()
        .keep(&mut transaction, run)
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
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
        .keep(&mut transaction, &a_run_going_on())
        .await
        .expect("keeping should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: the run is not kept
    assert_eq!(run_of(bench, "scene-catalog").await, None);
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
    };
}
