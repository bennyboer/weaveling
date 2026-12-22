use std::collections::HashSet;

use eventsourcing::GuestId;
use feedback_core::{CatalogError, KnownProjectGuestLink, KnownProjectGuests};
use transacting::Tried;

use crate::workbench::Committing;

/// What is told of whom a project knows, each in a transaction of its own, as a listener does:
/// since when they are known and at which version, or when they were forgotten.
enum Told {
    Joined(&'static str, &'static str, i64, u64),
    Consents(&'static str, bool, i64, u64),
    Left(&'static str, &'static str, i64, u64),
    Forgotten(&'static str, i64),
}

impl<C: KnownProjectGuests> Committing<'_, C> {
    async fn told_of_known(&self, told: &Told) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            match told {
                Told::Joined(known, guest, since, version) => {
                    self.catalog
                        .keep_joined_guest(
                            transaction,
                            &KnownProjectGuestLink::from(*known),
                            &GuestId::from(*guest),
                            clock::at(*since),
                            *version,
                        )
                        .await
                }
                Told::Consents(known, consents, since, version) => {
                    self.catalog
                        .keep_consent_to_mentions(
                            transaction,
                            &KnownProjectGuestLink::from(*known),
                            *consents,
                            clock::at(*since),
                            *version,
                        )
                        .await
                }
                Told::Left(known, guest, since, version) => {
                    self.catalog
                        .let_go_of_guest(
                            transaction,
                            &KnownProjectGuestLink::from(*known),
                            &GuestId::from(*guest),
                            clock::at(*since),
                            *version,
                        )
                        .await
                }
                Told::Forgotten(known, at) => {
                    self.catalog
                        .forget(
                            transaction,
                            &KnownProjectGuestLink::from(*known),
                            clock::at(*at),
                        )
                        .await
                }
            }
            .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

async fn told(catalog: &Committing<'_, impl KnownProjectGuests>, told: Vec<Told>) {
    for word in &told {
        catalog
            .told_of_known(word)
            .await
            .expect("keeping what is told should succeed");
    }
}

async fn told_of_mentions(
    catalog: &Committing<'_, impl KnownProjectGuests>,
    asked: &[&str],
) -> HashSet<GuestId> {
    let asked: Vec<GuestId> = asked.iter().map(|guest| GuestId::from(*guest)).collect();

    catalog
        .uncommitted()
        .told_of_mentions_among(&asked)
        .await
        .expect("asking should succeed")
}

fn guests(named: &[&str]) -> HashSet<GuestId> {
    named.iter().map(|guest| GuestId::from(*guest)).collect()
}

const ALL: [&str; 4] = [
    "guest_priya",
    "guest_priya_on_the_weft",
    "guest_jonas",
    "guest_mallory",
];

pub async fn a_guest_is_told_of_mentions_while_whom_their_project_knows_them_as_consents(
    catalog: &Committing<'_, impl KnownProjectGuests>,
) {
    // given: priya joined two copies as whom the loom knows, consenting, and jonas one, not consenting
    told(
        catalog,
        vec![
            Told::Joined("known_priya", "guest_priya", 1_000, 1),
            Told::Consents("known_priya", true, 1_000, 2),
            Told::Joined("known_priya", "guest_priya_on_the_weft", 1_000, 3),
            Told::Joined("known_jonas", "guest_jonas", 1_000, 1),
        ],
    )
    .await;

    // expect: both her guests are told of mentions, and neither jonas nor one never heard of
    assert_eq!(
        told_of_mentions(catalog, &ALL).await,
        guests(&["guest_priya", "guest_priya_on_the_weft"])
    );

    // when: she withdraws her consent
    told(
        catalog,
        vec![Told::Consents("known_priya", false, 1_000, 4)],
    )
    .await;

    // then: nobody is told of mentions
    assert!(told_of_mentions(catalog, &ALL).await.is_empty());
}

pub async fn the_newest_consent_holds_whatever_order_it_is_heard_in(
    catalog: &Committing<'_, impl KnownProjectGuests>,
) {
    // given: priya consenting, then withdrawing, the withdrawal heard first
    // and: jonas consenting heard before his joining, at the same time
    told(
        catalog,
        vec![
            Told::Joined("known_priya", "guest_priya", 1_000, 1),
            Told::Consents("known_priya", false, 1_000, 3),
            Told::Consents("known_priya", true, 1_000, 2),
            Told::Consents("known_jonas", true, 1_000, 2),
            Told::Joined("known_jonas", "guest_jonas", 1_000, 1),
        ],
    )
    .await;

    // expect: the withdrawal holds, and jonas is told of mentions
    assert_eq!(
        told_of_mentions(catalog, &ALL).await,
        guests(&["guest_jonas"])
    );
}

pub async fn a_guest_who_left_is_told_of_mentions_no_more(
    catalog: &Committing<'_, impl KnownProjectGuests>,
) {
    // given: priya joined two copies as whom the loom knows, consenting
    told(
        catalog,
        vec![
            Told::Joined("known_priya", "guest_priya", 1_000, 1),
            Told::Consents("known_priya", true, 1_000, 2),
            Told::Joined("known_priya", "guest_priya_on_the_weft", 1_000, 3),
        ],
    )
    .await;

    // when: her guest on the loom leaves, and one she never was is said to leave
    told(
        catalog,
        vec![
            Told::Left("known_priya", "guest_priya", 1_000, 4),
            Told::Left("known_priya", "guest_jonas", 1_000, 5),
        ],
    )
    .await;

    // then: only her guest on the weft is told of mentions
    assert_eq!(
        told_of_mentions(catalog, &ALL).await,
        guests(&["guest_priya_on_the_weft"])
    );
}

pub async fn a_guest_let_go_of_stays_so_when_their_joining_is_heard_late_but_not_when_they_join_again(
    catalog: &Committing<'_, impl KnownProjectGuests>,
) {
    // given: priya consenting, and her guest's leaving heard before its joining
    told(
        catalog,
        vec![
            Told::Consents("known_priya", true, 1_000, 2),
            Told::Left("known_priya", "guest_priya", 1_000, 4),
            Told::Joined("known_priya", "guest_priya", 1_000, 1),
        ],
    )
    .await;

    // expect: her guest is told of mentions no more
    assert!(told_of_mentions(catalog, &ALL).await.is_empty());

    // when: she joins again as the same guest, as an account does
    told(
        catalog,
        vec![Told::Joined("known_priya", "guest_priya", 1_000, 5)],
    )
    .await;

    // then: her guest is told of mentions again
    assert_eq!(
        told_of_mentions(catalog, &ALL).await,
        guests(&["guest_priya"])
    );
}

pub async fn whom_a_project_forgot_is_told_of_nothing_said_before_but_is_known_anew_after(
    catalog: &Committing<'_, impl KnownProjectGuests>,
) {
    // given: priya known to the loom, consenting
    told(
        catalog,
        vec![
            Told::Joined("known_priya", "guest_priya", 1_000, 1),
            Told::Consents("known_priya", true, 1_000, 2),
        ],
    )
    .await;

    // when: she is forgotten, and only then is a consent and a guest of hers from before heard, late
    told(
        catalog,
        vec![
            Told::Forgotten("known_priya", 3_000),
            Told::Consents("known_priya", true, 1_000, 5),
            Told::Joined("known_priya", "guest_priya_on_the_weft", 1_000, 4),
        ],
    )
    .await;

    // then: none of her guests is told of mentions
    assert!(told_of_mentions(catalog, &ALL).await.is_empty());

    // when: she joins anew after, consenting, known by the same id
    told(
        catalog,
        vec![
            Told::Joined("known_priya", "guest_jonas", 4_000, 1),
            Told::Consents("known_priya", true, 4_000, 2),
        ],
    )
    .await;

    // then: her new guest is told of mentions
    assert_eq!(
        told_of_mentions(catalog, &ALL).await,
        guests(&["guest_jonas"])
    );

    // when: the tombstones laid before a later time are let go of
    let mut transaction = catalog.begun().await;
    let let_go = catalog
        .uncommitted()
        .forget_tombstones_laid_before(&mut transaction, clock::at(5_000), 10)
        .await
        .expect("letting go should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // then: hers is let go of
    assert_eq!(let_go, 1);
}

pub async fn a_forgetting_heard_late_takes_only_what_was_told_of_whom_was_known_before_it(
    catalog: &Committing<'_, impl KnownProjectGuests>,
) {
    // given: priya known since 1_000 and consenting, then known anew since 4_000 and consenting,
    // her versions counted from the start, her forgetting at 3_000 not heard yet
    told(
        catalog,
        vec![
            Told::Joined("known_priya", "guest_priya", 1_000, 1),
            Told::Consents("known_priya", true, 1_000, 2),
            Told::Joined("known_priya", "guest_priya_on_the_weft", 4_000, 1),
            Told::Consents("known_priya", true, 4_000, 2),
        ],
    )
    .await;

    // when: the forgetting is heard
    told(catalog, vec![Told::Forgotten("known_priya", 3_000)]).await;

    // then: only the guest she joined as anew is told of mentions
    assert_eq!(
        told_of_mentions(catalog, &ALL).await,
        guests(&["guest_priya_on_the_weft"]),
        "her new life is known since after the forgetting, so the forgetting takes nothing of it"
    );
}

pub async fn what_is_told_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl KnownProjectGuests>,
) {
    // given: priya joined and consenting, told in a transaction
    let known = KnownProjectGuestLink::from("known_priya");
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .keep_joined_guest(
            &mut transaction,
            &known,
            &GuestId::from("guest_priya"),
            clock::at(1_000),
            1,
        )
        .await
        .expect("keeping a guest joined should succeed");
    catalog
        .uncommitted()
        .keep_consent_to_mentions(&mut transaction, &known, true, clock::at(1_000), 2)
        .await
        .expect("keeping a consent should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: she is not told of mentions
    assert!(told_of_mentions(catalog, &ALL).await.is_empty());
}

macro_rules! known_project_guests_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::workbench::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::known_project_guests_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! known_project_guests_conformance_tests {
    ($workbench:ty) => {
        $crate::known_project_guests_suite::known_project_guests_conformance_case!(
            $workbench,
            a_guest_is_told_of_mentions_while_whom_their_project_knows_them_as_consents
        );
        $crate::known_project_guests_suite::known_project_guests_conformance_case!(
            $workbench,
            the_newest_consent_holds_whatever_order_it_is_heard_in
        );
        $crate::known_project_guests_suite::known_project_guests_conformance_case!(
            $workbench,
            a_guest_who_left_is_told_of_mentions_no_more
        );
        $crate::known_project_guests_suite::known_project_guests_conformance_case!(
            $workbench,
            a_guest_let_go_of_stays_so_when_their_joining_is_heard_late_but_not_when_they_join_again
        );
        $crate::known_project_guests_suite::known_project_guests_conformance_case!(
            $workbench,
            whom_a_project_forgot_is_told_of_nothing_said_before_but_is_known_anew_after
        );
        $crate::known_project_guests_suite::known_project_guests_conformance_case!(
            $workbench,
            a_forgetting_heard_late_takes_only_what_was_told_of_whom_was_known_before_it
        );
        $crate::known_project_guests_suite::known_project_guests_conformance_case!(
            $workbench,
            what_is_told_in_a_transaction_that_is_dropped_is_gone
        );
    };
}

pub(crate) use {known_project_guests_conformance_case, known_project_guests_conformance_tests};
