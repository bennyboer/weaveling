use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use guests_core::{
    CatalogError, GuestName, KnownAs, KnownProjectGuestCatalog, KnownProjectGuestId,
    KnownProjectGuestSummary, ProjectLink, ReadingCopyLink, Subject,
};
use tombstones::Tombstones;
use transactions::{Transactions, Tried};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Catalog: KnownProjectGuestCatalog;

    async fn setup() -> Self;

    fn catalog(&self) -> &Self::Catalog;

    fn tombstones(&self) -> &dyn Tombstones;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

fn the_loom() -> ProjectLink {
    ProjectLink::from("project_loom")
}

fn by_address(name: &str) -> KnownAs {
    KnownAs::Address(EmailAddress::new(&format!("{name}@example.org")).expect("an address"))
}

/// Someone the loom knows, as they stand at a version, reachable or not, last contacted at a time.
/// Someone by address gave a name and was invited at their address; both read the loom and the weft.
fn known(
    who: KnownAs,
    version: u64,
    reachable: bool,
    last_contacted_at: i64,
) -> KnownProjectGuestSummary {
    let (name, invited_address) = match &who {
        KnownAs::Address(email) => (
            Some(GuestName::kept(format!("{} Raman", email.as_str()))),
            Some(email.clone()),
        ),
        KnownAs::Account(_) => (None, None),
    };

    KnownProjectGuestSummary {
        id: KnownProjectGuestId::of(&the_loom(), &who),
        version: Version::of(version),
        project: the_loom(),
        who,
        name,
        subjects: vec![
            Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            Subject::ReadingCopy(ReadingCopyLink::from("copy_weft")),
        ],
        invited_address,
        with_guests: true,
        reachable,
        last_contacted_at: clock::at(last_contacted_at),
    }
}

/// Keeps a known guest, in a transaction of its own, as the listener does.
async fn remembered<W: Workbench>(bench: &W, summary: &KnownProjectGuestSummary) {
    transactions::retrying!(bench.transactions(), |transaction| {
        bench
            .catalog()
            .remember(transaction, summary)
            .await
            .map_err(Tried::Refused)?;

        Ok(())
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("keeping a known guest should succeed");
}

/// Forgets a known guest at a time, in a transaction of its own.
async fn forgotten<W: Workbench>(bench: &W, known: &KnownProjectGuestId, at: i64) {
    transactions::retrying!(bench.transactions(), |transaction| {
        bench
            .catalog()
            .forget(transaction, known, clock::at(at))
            .await
            .map_err(Tried::Refused)?;

        Ok(())
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("forgetting a known guest should succeed");
}

async fn reachable<W: Workbench>(bench: &W) -> Vec<KnownProjectGuestSummary> {
    bench
        .catalog()
        .reachable_in(&the_loom())
        .await
        .expect("asking should succeed")
}

pub async fn the_reachable_known_guests_are_listed_the_longest_not_contacted_first<W: Workbench>(
    bench: &W,
) {
    // given: priya, who may be invited again, marta's account contacted before her, and lena, who may not
    let priya = known(by_address("priya"), 2, true, 2_000);
    let marta = known(
        KnownAs::Account(AccountId::from("account_marta")),
        1,
        true,
        1_000,
    );
    let lena = known(by_address("lena"), 1, false, 500);
    // and: someone another project knows
    let elsewhere = KnownProjectGuestSummary {
        id: KnownProjectGuestId::of(&ProjectLink::from("project_weft"), &by_address("priya")),
        project: ProjectLink::from("project_weft"),
        ..known(by_address("priya"), 1, true, 100)
    };
    for summary in [&priya, &marta, &lena, &elsewhere] {
        remembered(bench, summary).await;
    }

    // expect: marta and priya are listed as they were kept, the longest not contacted first
    assert_eq!(reachable(bench).await, vec![marta, priya]);
}

pub async fn a_newer_version_is_kept_and_an_older_one_heard_late_changes_nothing<W: Workbench>(
    bench: &W,
) {
    // given: priya kept at version 2, reachable
    remembered(bench, &known(by_address("priya"), 2, true, 2_000)).await;

    // when: version 1, CatalogError::backend, is heard of late
    remembered(bench, &known(by_address("priya"), 1, false, 1_000)).await;

    // then: she is listed as at version 2
    assert_eq!(
        reachable(bench).await,
        vec![known(by_address("priya"), 2, true, 2_000)]
    );

    // when: version 3 tells she may be invited no more
    remembered(bench, &known(by_address("priya"), 3, false, 2_000)).await;

    // then: she is listed no more
    assert!(reachable(bench).await.is_empty());
}

pub async fn a_known_guest_heard_of_late_after_being_forgotten_is_listed_only_once_they_join_again<
    W: Workbench,
>(
    bench: &W,
) {
    // given: priya kept, and forgotten later
    let priya = known(by_address("priya"), 2, true, 1_000);
    remembered(bench, &priya).await;
    forgotten(bench, &priya.id, 2_000).await;

    // when: how she stood at version 3, before she was forgotten, is heard of late
    remembered(bench, &known(by_address("priya"), 3, true, 1_500)).await;

    // then: she is not listed again
    assert!(reachable(bench).await.is_empty());

    // when: she joins again after it, her events beginning anew
    remembered(bench, &known(by_address("priya"), 1, true, 3_000)).await;

    // then: she is listed anew
    assert_eq!(
        reachable(bench).await,
        vec![known(by_address("priya"), 1, true, 3_000)]
    );
}

pub async fn those_without_a_guest_left_and_long_not_contacted_are_found_the_longest_first<
    W: Workbench,
>(
    bench: &W,
) {
    // given: priya and lena without a guest left, contacted at 1000 and 500, and tomas at 2000
    let without_guests = |who: KnownAs, last_contacted_at: i64| KnownProjectGuestSummary {
        with_guests: false,
        ..known(who, 1, true, last_contacted_at)
    };
    let (priya, lena, tomas) = (
        without_guests(by_address("priya"), 1_000),
        without_guests(by_address("lena"), 500),
        without_guests(by_address("tomas"), 2_000),
    );
    // and: marta's account, contacted long ago, with a guest left
    let marta = known(
        KnownAs::Account(AccountId::from("account_marta")),
        1,
        true,
        100,
    );
    for summary in [&priya, &lena, &tomas, &marta] {
        remembered(bench, summary).await;
    }

    // when: those last contacted before 1500 are asked for, all of them and one
    let asked = |at_most: u64| async move {
        bench
            .catalog()
            .guestless_contacted_before(clock::at(1_500), at_most)
            .await
            .expect("asking should succeed")
    };

    // then: lena and priya are found, the longest not contacted first, and lena alone when one is asked
    assert_eq!(asked(10).await, vec![lena.id, priya.id]);
    assert_eq!(asked(1).await, vec![lena.id]);
}

pub async fn a_known_guest_forgotten_again_stays_forgotten_from_the_later_time_until_its_tombstone_goes<
    W: Workbench,
>(
    bench: &W,
) {
    // given: priya forgotten at 1,000, again at 3,000, and a forgetting at 2,000 heard late
    let priya = known(by_address("priya"), 1, true, 100);
    forgotten(bench, &priya.id, 1_000).await;
    forgotten(bench, &priya.id, 3_000).await;
    forgotten(bench, &priya.id, 2_000).await;

    // when: how she stood at 2,500, before the later forgetting, is heard of late
    remembered(bench, &known(by_address("priya"), 2, true, 2_500)).await;

    // then: she is not listed again
    assert!(reachable(bench).await.is_empty());

    // when: the tombstones laid before 2,500 are let go
    let let_go = transactions::retrying!(bench.transactions(), |transaction| {
        let let_go = bench
            .tombstones()
            .forget_laid_before(transaction, clock::at(2_500), 10)
            .await
            .map_err(|failed| Tried::Refused(CatalogError::backend(failed)))?;

        Ok(let_go)
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("letting go of tombstones should succeed");

    // then: hers stays, as it was laid at the later time
    assert_eq!(let_go, 0);
    remembered(bench, &known(by_address("priya"), 2, true, 2_500)).await;
    assert!(reachable(bench).await.is_empty());
}

macro_rules! known_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::known_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::known_suite::$case(&bench).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! known_conformance_tests {
    ($workbench:ty) => {
        $crate::known_suite::known_conformance_case!(
            $workbench,
            the_reachable_known_guests_are_listed_the_longest_not_contacted_first
        );
        $crate::known_suite::known_conformance_case!(
            $workbench,
            a_newer_version_is_kept_and_an_older_one_heard_late_changes_nothing
        );
        $crate::known_suite::known_conformance_case!(
            $workbench,
            a_known_guest_heard_of_late_after_being_forgotten_is_listed_only_once_they_join_again
        );
        $crate::known_suite::known_conformance_case!(
            $workbench,
            those_without_a_guest_left_and_long_not_contacted_are_found_the_longest_first
        );
        $crate::known_suite::known_conformance_case!(
            $workbench,
            a_known_guest_forgotten_again_stays_forgotten_from_the_later_time_until_its_tombstone_goes
        );
    };
}

pub(crate) use known_conformance_case;
pub(crate) use known_conformance_tests;
