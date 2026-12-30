use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use guests_core::{
    AccessToken, CatalogError, GuestCatalog, GuestId, GuestInvitationId, GuestName, GuestSummary,
    Joiner, ProjectLink, Purpose, ReadingCopyLink, Subject, Through,
};
use tombstones::Tombstones;
use transactions::{Transaction, Transactions, Tried};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Catalog: GuestCatalog;

    async fn setup() -> Self;

    fn catalog(&self) -> &Self::Catalog;

    fn tombstones(&self) -> &dyn Tombstones;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Catalog> {
        Committing {
            catalog: self.catalog(),
            tombstones: self.tombstones(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

/// The list of guests, each write made in a transaction of its own and committed, as a listener's are.
pub struct Committing<'a, C> {
    pub catalog: &'a C,
    tombstones: &'a dyn Tombstones,
    transactions: &'a dyn Transactions,
}

impl<C: GuestCatalog> Committing<'_, C> {
    async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    async fn try_remember(&self, summary: &GuestSummary) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    async fn remember(&self, summary: &GuestSummary) {
        self.try_remember(summary)
            .await
            .expect("remembering should succeed");
    }

    async fn mark_active(&self, guest: &GuestId, at: i64) {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .mark_active(transaction, guest, clock::at(at))
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<CatalogError>| tried.answered(CatalogError::backend))
        .expect("keeping a guest active should succeed");
    }

    async fn with_access_token(&self, token: &str) -> Option<GuestSummary> {
        self.catalog
            .with_access_token(&AccessToken::given(token).digest())
            .await
            .expect("asking should succeed")
    }
}

fn an_address(name: &str) -> EmailAddress {
    EmailAddress::new(&format!("{name}@example.org")).expect("an address is fine")
}

/// Someone without an account, under a name, perhaps with an address, and with the access token given.
fn named(name: &str, email: Option<EmailAddress>, token: &str) -> Joiner {
    Joiner::Named {
        name: GuestName::new(name).expect("a name is fine"),
        email,
        access_token: AccessToken::given(token).digest(),
    }
}

/// A guest who joined at a time under a name, at a version, with an access token of their own,
/// and an address named for them.
fn a_guest(name: &str, joined_at: i64, version: u64) -> GuestSummary {
    a_joiner(
        named(name, Some(an_address(name)), &format!("token-of-{name}")),
        joined_at,
        version,
    )
}

/// Whoever joined at a time, at a version.
fn a_joiner(who: Joiner, joined_at: i64, version: u64) -> GuestSummary {
    GuestSummary {
        id: GuestId::generate(clock::at(joined_at)),
        version: Version::of(version),
        invitation: GuestInvitationId::generate(clock::at(1_000)),
        subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
        project: ProjectLink::from("project_loom"),
        through: Through::Purpose(Purpose::new("Writing group").expect("a purpose is fine")),
        who,
        joined_at: clock::at(joined_at),
        shut_out_at: None,
        shut_out_settled: false,
    }
}

pub async fn a_guest_is_kept_with_what_they_came_through(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya came through a link made for her address, jonas through one for the writing group
    let priya = GuestSummary {
        through: Through::Address(an_address("Priya")),
        ..a_guest("Priya", 2_000, 1)
    };
    let jonas = a_guest("Jonas", 3_000, 1);
    for guest in [&priya, &jonas] {
        catalog.remember(guest).await;
    }

    // then: each is found as kept, with what they came through
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(priya)
    );
    assert_eq!(
        catalog.with_access_token("token-of-Jonas").await,
        Some(jonas)
    );
}

pub async fn a_guest_is_found_by_the_digest_of_their_access_token(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya and jonas joined
    let (priya, jonas) = (a_guest("Priya", 2_000, 1), a_guest("Jonas", 3_000, 1));
    for guest in [&priya, &jonas] {
        catalog.remember(guest).await;
    }

    // then: each is found by their own access token, as kept
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(priya)
    );
    assert_eq!(
        catalog.with_access_token("token-of-Jonas").await,
        Some(jonas)
    );
    // and: a token nobody was given finds nobody
    assert_eq!(catalog.with_access_token("nobody's").await, None);
}

pub async fn a_guest_is_kept_under_the_name_and_with_the_access_token_of_their_latest_version(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya kept as she joined
    let first = a_guest("Priya", 2_000, 1);
    catalog.remember(&first).await;

    // when: her second version is heard, under the name she later gave and with her link renewed
    let later = GuestSummary {
        version: Version::of(2),
        who: named(
            "Priya R.",
            Some(an_address("Priya")),
            "priya's renewed token",
        ),
        ..first.clone()
    };
    catalog.remember(&later).await;

    // then: she is found by the renewed token, as at her second version
    assert_eq!(
        catalog.with_access_token("priya's renewed token").await,
        Some(later)
    );
    // and: the token she joined with finds nobody any more
    assert_eq!(catalog.with_access_token("token-of-Priya").await, None);
}

pub async fn a_version_heard_late_changes_nothing(catalog: &Committing<'_, impl GuestCatalog>) {
    // given: priya kept at her second version, under the name she later gave
    let first = a_guest("Priya", 2_000, 1);
    let later = GuestSummary {
        version: Version::of(2),
        who: named("Priya R.", Some(an_address("Priya")), "token-of-Priya"),
        ..first.clone()
    };
    catalog.remember(&later).await;

    // when: her first version is heard late
    catalog.remember(&first).await;

    // then: she is kept as at her second
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(later)
    );
}

pub async fn remembering_at_the_version_kept_writes_it_again(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya kept
    let first = a_guest("Priya", 2_000, 1);
    catalog.remember(&first).await;

    // when: she is remembered again at the same version, as a rebuild writing her anew does
    let mended = GuestSummary {
        who: named("Priya R.", Some(an_address("Priya")), "token-of-Priya"),
        ..first
    };
    catalog.remember(&mended).await;

    // then: she is kept as written again
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(mended),
        "a rebuild mends what is kept at the same version"
    );
}

pub async fn every_guest_kept_is_walked_in_the_order_of_its_id_and_counted(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: three guests, kept out of the order they joined in
    let kept = [
        a_guest("Priya", 3_000, 1),
        a_guest("Marta", 1_000, 1),
        a_guest("Lena", 2_000, 1),
    ];
    for summary in &kept {
        catalog.remember(summary).await;
    }
    let mut in_order: Vec<GuestId> = kept.iter().map(|summary| summary.id).collect();
    in_order.sort_by_key(GuestId::to_string);

    // when: they are walked two at a time
    let first = catalog
        .catalog
        .ids_after(None, 2)
        .await
        .expect("walking should succeed");
    let rest = catalog
        .catalog
        .ids_after(first.last().copied(), 2)
        .await
        .expect("walking should succeed");

    // then: each comes once, in the order of its id
    assert_eq!([first, rest].concat(), in_order);
    // and: all three are counted
    assert_eq!(
        catalog
            .catalog
            .count()
            .await
            .expect("counting should succeed"),
        3
    );
}

pub async fn what_an_account_joined_is_found_the_latest_first_and_nobody_else_s(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: marta joined two subjects as herself, the second later through a link made for her account,
    // priya joined without an account, and ada joined one as herself
    let marta = || Joiner::Account(AccountId::from("account_marta"));
    let first = a_joiner(marta(), 2_000, 1);
    let later = GuestSummary {
        subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_weft")),
        through: Through::Account,
        ..a_joiner(marta(), 3_000, 1)
    };
    let adas = a_joiner(Joiner::Account(AccountId::from("account_ada")), 4_000, 1);
    for joined in [&first, &later, &a_guest("Priya", 5_000, 1), &adas] {
        catalog.remember(joined).await;
    }

    // when: what marta joined is asked for
    let found = catalog
        .catalog
        .joined_by(&AccountId::from("account_marta"))
        .await
        .expect("asking should succeed");

    // then: her two are found, the latest first, and nobody else's
    assert_eq!(found, vec![later, first]);
}

pub async fn whoever_joined_a_subject_is_found_the_first_to_join_first(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya and jonas joined the loom, jonas first, marta joined it as herself, and lena another copy
    let priya = a_guest("Priya", 3_000, 1);
    let jonas = a_guest("Jonas", 2_000, 1);
    let marta = a_joiner(Joiner::Account(AccountId::from("account_marta")), 4_000, 1);
    let lena = GuestSummary {
        subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_weft")),
        ..a_guest("Lena", 1_000, 1)
    };
    for joined in [&priya, &jonas, &marta, &lena] {
        catalog.remember(joined).await;
    }

    // when: who joined the loom is asked for
    let found = catalog
        .catalog
        .guests_on(&Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")))
        .await
        .expect("asking should succeed");

    // then: jonas, priya and marta are found, in the order they joined, and not lena
    assert_eq!(found, vec![jonas, priya, marta]);
}

pub async fn a_guest_is_kept_shut_out_since_their_version_tells_it_and_let_back_in_after(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya kept as she joined
    let joined = a_guest("Priya", 2_000, 1);
    catalog.remember(&joined).await;

    // when: her second version is heard, shut out
    let shut_out = GuestSummary {
        version: Version::of(2),
        shut_out_at: Some(clock::at(3_000)),
        ..joined.clone()
    };
    catalog.remember(&shut_out).await;

    // then: she is kept shut out since then
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(shut_out.clone())
    );

    // when: her third is heard, let back in
    let let_back_in = GuestSummary {
        version: Version::of(3),
        shut_out_at: None,
        ..joined
    };
    catalog.remember(&let_back_in).await;

    // then: she is kept let in
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(let_back_in)
    );
}

pub async fn the_shut_outs_yet_to_settle_are_found_the_longest_shut_out_first(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya shut out first, jonas later, lena shut out and settled, otto let in, and mallory shut out just now
    let shut_out = |name: &str, at: Option<i64>, settled: bool| GuestSummary {
        shut_out_at: at.map(clock::at),
        shut_out_settled: settled,
        ..a_guest(name, 1_000, 1)
    };
    let priya = shut_out("Priya", Some(2_000), false);
    let jonas = shut_out("Jonas", Some(3_000), false);
    for guest in [
        &jonas,
        &priya,
        &shut_out("Lena", Some(1_500), true),
        &shut_out("Otto", None, false),
        &shut_out("Mallory", Some(9_000), false),
    ] {
        catalog.remember(guest).await;
    }
    let due = |at_most| async move {
        catalog
            .catalog
            .shut_out_unsettled_before(clock::at(5_000), at_most)
            .await
            .expect("asking should succeed")
    };

    // then: those shut out before the time and not settled are found, the longest shut out first, no more than asked
    assert_eq!(due(10).await, vec![priya.id, jonas.id]);
    assert_eq!(due(1).await, vec![priya.id]);
}

pub async fn the_guests_without_an_account_last_active_before_a_time_are_found_the_longest_inactive_first(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya joined at 1,000, jonas at 2,000, lena at 3,000, and marta as an account at 1,000
    let priya = a_guest("Priya", 1_000, 1);
    let jonas = a_guest("Jonas", 2_000, 1);
    let lena = a_guest("Lena", 3_000, 1);
    let marta = a_joiner(Joiner::Account(AccountId::from("account_marta")), 1_000, 1);
    for guest in [&priya, &jonas, &lena, &marta] {
        catalog.remember(guest).await;
    }
    let inactive = |at_most| async move {
        catalog
            .catalog
            .inactive_since(clock::at(2_500), at_most)
            .await
            .expect("asking should succeed")
    };

    // then: those who joined before the time count as last active then, the longest inactive first
    assert_eq!(inactive(10).await, vec![priya.id, jonas.id]);
    // and: no more than asked
    assert_eq!(inactive(1).await, vec![priya.id]);

    // when: priya is active at 4,000
    catalog.mark_active(&priya.id, 4_000).await;

    // then: she is found no more
    assert_eq!(inactive(10).await, vec![jonas.id]);

    // when: she is told active at 1,500 later, and at 2,000 again by a later version of hers
    catalog.mark_active(&priya.id, 1_500).await;
    catalog
        .remember(&GuestSummary {
            version: Version::of(2),
            ..priya.clone()
        })
        .await;

    // then: she stays active since 4,000
    assert_eq!(inactive(10).await, vec![jonas.id]);
}

pub async fn a_guest_not_listed_is_not_kept_active_and_one_forgotten_is_found_inactive_no_more(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya and jonas joined at 1,000, and priya was forgotten
    let priya = a_guest("Priya", 1_000, 1);
    let jonas = a_guest("Jonas", 1_000, 1);
    for guest in [&priya, &jonas] {
        catalog.remember(guest).await;
    }
    let mut transaction = catalog.begun().await;
    catalog
        .catalog
        .forget(&mut transaction, &priya.id, clock::at(1_500))
        .await
        .expect("forgetting should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: priya is told active
    catalog.mark_active(&priya.id, 2_000).await;

    // then: only jonas is found inactive
    assert_eq!(
        catalog
            .catalog
            .inactive_since(clock::at(5_000), 10)
            .await
            .expect("asking should succeed"),
        vec![jonas.id]
    );
}

pub async fn accounts_that_joined_are_kept_beside_the_guests_without_access_tokens(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya joined
    let priya = a_guest("Priya", 2_000, 1);
    catalog.remember(&priya).await;

    // when: two accounts join as themselves, neither with an access token
    let joined = [
        catalog
            .try_remember(&a_joiner(
                Joiner::Account(AccountId::from("account_ada")),
                3_000,
                1,
            ))
            .await,
        catalog
            .try_remember(&a_joiner(
                Joiner::Account(AccountId::from("account_marta")),
                4_000,
                1,
            ))
            .await,
    ];

    // then: both are kept
    assert!(joined.iter().all(Result::is_ok));
    // and: priya is still found by her token, as she was
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(priya)
    );
}

pub async fn no_two_guests_are_kept_with_the_same_access_token(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya kept
    let priya = a_guest("Priya", 2_000, 1);
    catalog.remember(&priya).await;

    // when: another guest is told with her access token
    let refused = catalog
        .try_remember(&a_joiner(
            named("Mallory", None, "token-of-Priya"),
            3_000,
            1,
        ))
        .await;

    // then: it is refused, and her token still leads to her alone
    assert!(refused.is_err());
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(priya)
    );
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: a guest written in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .catalog
        .remember(&mut transaction, &a_guest("Priya", 2_000, 1))
        .await
        .expect("remembering should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: nobody was kept
    assert_eq!(catalog.with_access_token("token-of-Priya").await, None);
}

pub async fn a_guest_is_found_by_the_invitation_and_address_they_joined_with_the_latest_if_several(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya joined one invitation twice with her address, and another once; jonas left no address
    let first = a_guest("Priya", 2_000, 1);
    let again = GuestSummary {
        invitation: first.invitation,
        ..a_joiner(
            named("Priya", Some(an_address("Priya")), "priya's second"),
            3_000,
            1,
        )
    };
    let elsewhere = GuestSummary {
        invitation: GuestInvitationId::generate(clock::at(1_500)),
        ..a_joiner(
            named("Priya", Some(an_address("Priya")), "priya's elsewhere"),
            4_000,
            1,
        )
    };
    let jonas = a_joiner(named("Jonas", None, "token-of-Jonas"), 5_000, 1);
    for guest in [&first, &again, &elsewhere, &jonas] {
        catalog.remember(guest).await;
    }
    let joined_with = |invitation: GuestInvitationId, email: EmailAddress| async move {
        catalog
            .catalog
            .joined_with(&invitation, &email)
            .await
            .expect("asking should succeed")
    };

    // then: through the first invitation with her address, the latest of her two is found
    assert_eq!(
        joined_with(first.invitation, an_address("Priya")).await,
        Some(again)
    );
    // and: through the other, the one who joined there
    assert_eq!(
        joined_with(elsewhere.invitation, an_address("Priya")).await,
        Some(elsewhere)
    );
    // and: an address nobody joined with finds nobody, nor does one who left none
    assert_eq!(
        joined_with(first.invitation, an_address("Jonas")).await,
        None
    );
}

pub async fn the_guests_who_joined_through_an_invitation_are_found_forgotten_and_listed_again_only_if_they_join_again(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya and jonas joined through the writing group's invitation, and lena through another
    let group = GuestInvitationId::generate(clock::at(1_000));
    let (priya, jonas) = (
        GuestSummary {
            invitation: group,
            ..a_guest("Priya", 2_000, 1)
        },
        GuestSummary {
            invitation: group,
            ..a_guest("Jonas", 3_000, 1)
        },
    );
    let lena = a_guest("Lena", 4_000, 1);
    for guest in [&priya, &jonas, &lena] {
        catalog.remember(guest).await;
    }

    // then: priya and jonas are found as those who joined through the group's
    let mut through_group = vec![priya.id, jonas.id];
    through_group.sort();
    assert_eq!(
        catalog
            .catalog
            .joined_through(&group)
            .await
            .expect("asking should succeed"),
        through_group
    );

    // when: priya is forgotten, and only then is a later version of her heard
    let mut transaction = catalog.begun().await;
    catalog
        .catalog
        .forget(&mut transaction, &priya.id, clock::at(10_000))
        .await
        .expect("forgetting should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
    catalog
        .remember(&GuestSummary {
            version: Version::of(2),
            ..priya.clone()
        })
        .await;

    // then: she is listed nowhere, nor found by her access token, and the others stay
    assert_eq!(
        catalog
            .catalog
            .joined_through(&group)
            .await
            .expect("asking should succeed"),
        vec![jonas.id]
    );
    assert_eq!(catalog.with_access_token("token-of-Priya").await, None);
    assert_eq!(catalog.with_access_token("token-of-Lena").await, Some(lena));

    // when: she joins again after, under the same id, through another invitation, as an account does
    let again = GuestSummary {
        invitation: GuestInvitationId::generate(clock::at(10_500)),
        joined_at: clock::at(11_000),
        ..priya.clone()
    };
    catalog.remember(&again).await;

    // then: she is listed anew, as she joined again
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(again)
    );

    // when: the tombstones laid before a later time are forgotten
    let mut transaction = catalog.begun().await;
    let forgotten = catalog
        .tombstones
        .forget_laid_before(&mut transaction, clock::at(20_000), 10)
        .await
        .expect("forgetting tombstones should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // then: hers is let go of, once
    assert_eq!(forgotten, 1);
}

macro_rules! guests_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::guests_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::guests_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! guests_conformance_tests {
    ($workbench:ty) => {
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            remembering_at_the_version_kept_writes_it_again
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            every_guest_kept_is_walked_in_the_order_of_its_id_and_counted
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_is_kept_with_what_they_came_through
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            the_guests_who_joined_through_an_invitation_are_found_forgotten_and_listed_again_only_if_they_join_again
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_is_found_by_the_digest_of_their_access_token
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_is_kept_under_the_name_and_with_the_access_token_of_their_latest_version
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_version_heard_late_changes_nothing
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            accounts_that_joined_are_kept_beside_the_guests_without_access_tokens
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            the_guests_without_an_account_last_active_before_a_time_are_found_the_longest_inactive_first
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_not_listed_is_not_kept_active_and_one_forgotten_is_found_inactive_no_more
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            what_an_account_joined_is_found_the_latest_first_and_nobody_else_s
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            whoever_joined_a_subject_is_found_the_first_to_join_first
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_is_kept_shut_out_since_their_version_tells_it_and_let_back_in_after
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            the_shut_outs_yet_to_settle_are_found_the_longest_shut_out_first
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            no_two_guests_are_kept_with_the_same_access_token
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_is_found_by_the_invitation_and_address_they_joined_with_the_latest_if_several
        );
    };
}

pub(crate) use {guests_conformance_case, guests_conformance_tests};
