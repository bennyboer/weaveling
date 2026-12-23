use time::OffsetDateTime;

use crate::{ChoreLeases, Lease};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Leases: ChoreLeases;

    async fn setup() -> Self;

    fn leases(&self) -> &Self::Leases;

    async fn cleanup(self);
}

fn at(seconds: i64) -> OffsetDateTime {
    clock::at(seconds)
}

async fn taken<W: Workbench>(bench: &W, lease: &str, now: i64, until: i64) -> Lease {
    bench
        .leases()
        .take(lease, at(now), at(until))
        .await
        .expect("taking should succeed")
}

async fn handed_back<W: Workbench>(bench: &W, lease: &str) -> bool {
    bench
        .leases()
        .hand_back(lease)
        .await
        .expect("handing back should succeed")
}

pub async fn a_lease_no_one_holds_is_taken<W: Workbench>(bench: &W) {
    // expect: a lease never taken is taken
    assert_eq!(taken(bench, "forget", 100, 160).await, Lease::Taken);
}

pub async fn a_lease_held_is_not_taken_again_until_it_runs_out<W: Workbench>(bench: &W) {
    // given: a lease held until 160
    taken(bench, "forget", 100, 160).await;

    // expect: it is held while it lasts, and tells until when
    assert_eq!(
        taken(bench, "forget", 159, 219).await,
        Lease::HeldUntil(at(160))
    );
    // and: it is taken once it has run out
    assert_eq!(taken(bench, "forget", 160, 220).await, Lease::Taken);
    // and: then held until the new end
    assert_eq!(
        taken(bench, "forget", 161, 221).await,
        Lease::HeldUntil(at(220))
    );
}

pub async fn each_lease_is_held_on_its_own<W: Workbench>(bench: &W) {
    // given: one lease held
    taken(bench, "forget", 100, 160).await;

    // expect: another one is taken all the same
    assert_eq!(taken(bench, "sweep", 100, 160).await, Lease::Taken);
}

pub async fn a_lease_handed_back_is_taken_again_at_once<W: Workbench>(bench: &W) {
    // given: a lease held
    taken(bench, "alarm", 100, 3_700).await;

    // when: it is handed back
    let was_held = handed_back(bench, "alarm").await;

    // then: there was one to hand back
    assert!(was_held);
    // and: it is taken again at once
    assert_eq!(taken(bench, "alarm", 101, 3_701).await, Lease::Taken);
}

pub async fn a_lease_run_out_is_still_handed_back_but_one_never_taken_is_not<W: Workbench>(
    bench: &W,
) {
    // given: a lease that has run out
    taken(bench, "alarm", 100, 160).await;

    // expect: it is handed back, once
    assert!(handed_back(bench, "alarm").await);
    assert!(!handed_back(bench, "alarm").await);
    // and: one never taken is not
    assert!(!handed_back(bench, "never").await);
}

pub async fn a_lease_taken_by_several_at_once_is_taken_by_one_and_held_for_the_rest<
    W: Workbench,
>(
    bench: &W,
) {
    // given: a lease held before, which has run out
    taken(bench, "sweep", 0, 60).await;

    // when: four instances take it at once
    let take = || bench.leases().take("sweep", at(100), at(160));
    let (first, second, third, fourth) = tokio::join!(take(), take(), take(), take());

    // then: each is answered
    let answers: Vec<Lease> = [first, second, third, fourth]
        .into_iter()
        .map(|answer| answer.expect("taking at once should be answered, not fail"))
        .collect();
    // and: one of them took it, and the others were told until when it is held
    assert_eq!(
        answers
            .iter()
            .filter(|answer| **answer == Lease::Taken)
            .count(),
        1,
        "answered {answers:?}"
    );
    assert!(
        answers
            .iter()
            .all(|answer| matches!(answer, Lease::Taken) || *answer == Lease::HeldUntil(at(160))),
        "answered {answers:?}"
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
        $crate::conformance_case!($workbench, a_lease_no_one_holds_is_taken);
        $crate::conformance_case!(
            $workbench,
            a_lease_held_is_not_taken_again_until_it_runs_out
        );
        $crate::conformance_case!($workbench, each_lease_is_held_on_its_own);
        $crate::conformance_case!($workbench, a_lease_handed_back_is_taken_again_at_once);
        $crate::conformance_case!(
            $workbench,
            a_lease_run_out_is_still_handed_back_but_one_never_taken_is_not
        );
        $crate::conformance_case!(
            $workbench,
            a_lease_taken_by_several_at_once_is_taken_by_one_and_held_for_the_rest
        );
    };
}
