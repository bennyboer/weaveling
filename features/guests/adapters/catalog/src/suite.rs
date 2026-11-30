use transacting::{Transaction, Transactions, Tried};

use eventsourcing::Version;
use guests_core::{
    CatalogError, GuestInvitationCatalog, GuestInvitationId, GuestInvitationSummary, KnownSubject,
    LinkToken, ProjectLink, Purpose, ReadingCopyLink, Subject, SubjectCatalog,
};
use time::OffsetDateTime;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Invitations: GuestInvitationCatalog;
    type Subjects: SubjectCatalog;

    async fn setup() -> Self;

    fn invitations(&self) -> &Self::Invitations;

    fn subjects(&self) -> &Self::Subjects;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Invitations, Self::Subjects> {
        Committing {
            invitations: self.invitations(),
            subjects: self.subjects(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

/// The lists, each write made in a transaction of its own and committed.
pub struct Committing<'a, I, S> {
    pub invitations: &'a I,
    pub subjects: &'a S,
    transactions: &'a dyn Transactions,
}

fn unreachable(failure: transacting::Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

impl<I: GuestInvitationCatalog, S: SubjectCatalog> Committing<'_, I, S> {
    pub async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    async fn remember(&self, summary: &GuestInvitationSummary) {
        transacting::retrying!(self.transactions, |transaction| {
            self.invitations
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("remembering should succeed");
    }

    async fn forget(&self, invitation: &GuestInvitationId, at: OffsetDateTime) {
        transacting::retrying!(self.transactions, |transaction| {
            self.invitations
                .forget(transaction, invitation, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("forgetting should succeed");
    }

    async fn forget_invitation_tombstones(&self, before: OffsetDateTime, at_most: u64) -> u64 {
        transacting::retrying!(self.transactions, |transaction| {
            self.invitations
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("forgetting tombstones should succeed")
    }

    async fn keep(&self, subject: &Subject, known: &KnownSubject, version: u64) {
        transacting::retrying!(self.transactions, |transaction| {
            self.subjects
                .keep(transaction, subject, known, version)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("keeping should succeed");
    }

    async fn forget_subject(&self, subject: &Subject, at: OffsetDateTime) {
        transacting::retrying!(self.transactions, |transaction| {
            self.subjects
                .forget(transaction, subject, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("forgetting should succeed");
    }

    async fn forget_subject_tombstones(&self, before: OffsetDateTime, at_most: u64) -> u64 {
        transacting::retrying!(self.transactions, |transaction| {
            self.subjects
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
        .expect("forgetting tombstones should succeed")
    }

    async fn on(&self, copy: &str) -> Vec<GuestInvitationSummary> {
        self.invitations
            .invitations_on(&a_copy(copy))
            .await
            .expect("listing should succeed")
    }
}

fn a_copy(copy: &str) -> Subject {
    Subject::ReadingCopy(ReadingCopyLink::from(copy))
}

/// An invitation to a copy issued at a time, at a version, with a token of its own.
fn an_invitation(copy: &str, issued_at: i64, version: u64) -> GuestInvitationSummary {
    GuestInvitationSummary {
        id: GuestInvitationId::generate(clock::at(issued_at)),
        version: Version::of(version),
        subject: a_copy(copy),
        project: ProjectLink::from("project_loom"),
        purpose: Purpose::new("For Lena").expect("a purpose is fine"),
        token: LinkToken::kept(format!("token-{copy}-{issued_at}")),
        joined: 0,
        at_most: Some(3),
        asks_password: true,
        issued_at: clock::at(issued_at),
        withdrawn_at: None,
        deleted_at: None,
    }
}

fn withdrawn(summary: GuestInvitationSummary, at: i64) -> GuestInvitationSummary {
    GuestInvitationSummary {
        version: Version::of(summary.version.count() + 1),
        withdrawn_at: Some(clock::at(at)),
        ..summary
    }
}

fn deleted(summary: GuestInvitationSummary, at: i64) -> GuestInvitationSummary {
    GuestInvitationSummary {
        version: Version::of(summary.version.count() + 1),
        deleted_at: Some(clock::at(at)),
        ..summary
    }
}

pub async fn a_subject_s_invitations_are_listed_newest_first_withdrawn_ones_last_and_deleted_ones_not(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: four invitations to the loom, one withdrawn and one deleted, and one to the weft
    let older = an_invitation("copy_loom", 1_000, 1);
    let newer = an_invitation("copy_loom", 2_000, 1);
    let gone_back = withdrawn(an_invitation("copy_loom", 3_000, 1), 3_500);
    let removed = deleted(an_invitation("copy_loom", 4_000, 1), 4_500);
    let elsewhere = an_invitation("copy_weft", 5_000, 1);
    for summary in [&older, &newer, &gone_back, &removed, &elsewhere] {
        catalog.remember(summary).await;
    }

    // then: the loom's are listed as kept, the newest working one first, the withdrawn one last, the deleted one not
    assert_eq!(catalog.on("copy_loom").await, vec![newer, older, gone_back]);
    // and: the weft's alone on it
    assert_eq!(catalog.on("copy_weft").await, vec![elsewhere]);
}

pub async fn a_version_heard_late_changes_nothing(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: an invitation kept as withdrawn, at its second version
    let issued = an_invitation("copy_loom", 1_000, 1);
    let later = withdrawn(issued.clone(), 2_000);
    catalog.remember(&later).await;

    // when: its first version is heard late
    catalog.remember(&issued).await;

    // then: it stays withdrawn
    assert_eq!(catalog.on("copy_loom").await, vec![later]);
}

pub async fn the_invitations_withdrawn_or_deleted_before_a_time_are_found_no_more_than_asked(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: invitations withdrawn at 2,000 and 4,000, deleted at 2,000 and 4,000, and one working
    let early_withdrawn = withdrawn(an_invitation("copy_loom", 1_000, 1), 2_000);
    let late_withdrawn = withdrawn(an_invitation("copy_loom", 1_100, 1), 4_000);
    let early_deleted = deleted(an_invitation("copy_loom", 1_200, 1), 2_000);
    let late_deleted = deleted(an_invitation("copy_loom", 1_300, 1), 4_000);
    let working = an_invitation("copy_loom", 1_400, 1);
    for summary in [
        &early_withdrawn,
        &late_withdrawn,
        &early_deleted,
        &late_deleted,
        &working,
    ] {
        catalog.remember(summary).await;
    }

    // then: those withdrawn before 3,000 and not deleted are found
    assert_eq!(
        catalog
            .invitations
            .withdrawn_before(clock::at(3_000), 10)
            .await
            .expect("asking should succeed"),
        vec![early_withdrawn.id]
    );
    // and: those deleted before 3,000
    assert_eq!(
        catalog
            .invitations
            .deleted_before(clock::at(3_000), 10)
            .await
            .expect("asking should succeed"),
        vec![early_deleted.id]
    );
    // and: no more than asked
    assert_eq!(
        catalog
            .invitations
            .deleted_before(clock::at(5_000), 1)
            .await
            .expect("asking should succeed")
            .len(),
        1
    );
}

pub async fn an_invitation_forgotten_is_not_listed_again_and_its_tombstone_goes_once_old(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: two invitations deleted, forgotten at 10,000 and 20,000
    let first = deleted(an_invitation("copy_loom", 1_000, 1), 5_000);
    let second = deleted(an_invitation("copy_loom", 2_000, 1), 5_000);
    for (summary, at) in [(&first, 10_000), (&second, 20_000)] {
        catalog.remember(summary).await;
        catalog.forget(&summary.id, clock::at(at)).await;
    }

    // when: a late version of the first is heard
    catalog.remember(&withdrawn(first.clone(), 6_000)).await;

    // then: it is not listed again, nor found to be forgotten
    assert!(catalog.on("copy_loom").await.is_empty());
    assert!(
        catalog
            .invitations
            .deleted_before(clock::at(30_000), 10)
            .await
            .expect("asking should succeed")
            .is_empty()
    );
    // and: the tombstones laid before 15,000 go, no more than asked, the older first
    assert_eq!(
        catalog
            .forget_invitation_tombstones(clock::at(30_000), 1)
            .await,
        1
    );
    assert_eq!(
        catalog
            .forget_invitation_tombstones(clock::at(15_000), 10)
            .await,
        0
    );
    assert_eq!(
        catalog
            .forget_invitation_tombstones(clock::at(30_000), 10)
            .await,
        1
    );
}

pub async fn a_subject_is_known_as_last_told_until_it_is_gone_and_a_late_word_brings_it_not_back(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: the loom heard of twice, open until 9,000 then extended to 12,000, and the older word heard late
    let loom = a_copy("copy_loom");
    let open_until = |at| KnownSubject {
        project: ProjectLink::from("project_loom"),
        open_until: Some(clock::at(at)),
    };
    catalog.keep(&loom, &open_until(12_000), 2).await;
    catalog.keep(&loom, &open_until(9_000), 1).await;

    // then: it is known as last told
    assert_eq!(
        catalog
            .subjects
            .known(&loom)
            .await
            .expect("asking should succeed"),
        Some(open_until(12_000))
    );

    // when: it is gone, and a late word of it is heard
    catalog.forget_subject(&loom, clock::at(20_000)).await;
    catalog.keep(&loom, &open_until(15_000), 3).await;

    // then: it is known no more
    assert_eq!(
        catalog
            .subjects
            .known(&loom)
            .await
            .expect("asking should succeed"),
        None
    );
    // and: its tombstone goes once old
    assert_eq!(
        catalog
            .forget_subject_tombstones(clock::at(10_000), 10)
            .await,
        0
    );
    assert_eq!(
        catalog
            .forget_subject_tombstones(clock::at(30_000), 10)
            .await,
        1
    );
}

pub async fn the_subjects_closed_before_a_time_are_found_and_none_open_without_end(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: a copy closing at 1,000, one at 5,000, and one open without end
    for (copy, open_until) in [
        ("copy_early", Some(1_000)),
        ("copy_late", Some(5_000)),
        ("copy_open", None),
    ] {
        catalog
            .keep(
                &a_copy(copy),
                &KnownSubject {
                    project: ProjectLink::from("project_loom"),
                    open_until: open_until.map(clock::at),
                },
                1,
            )
            .await;
    }

    // then: only the one closed before 2,000 is found
    assert_eq!(
        catalog
            .subjects
            .closed_before(clock::at(2_000))
            .await
            .expect("asking should succeed"),
        vec![a_copy("copy_early")]
    );
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: an invitation and a subject written in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .invitations
        .remember(&mut transaction, &an_invitation("copy_loom", 1_000, 1))
        .await
        .expect("remembering should succeed");
    catalog
        .subjects
        .keep(
            &mut transaction,
            &a_copy("copy_loom"),
            &KnownSubject {
                project: ProjectLink::from("project_loom"),
                open_until: None,
            },
            1,
        )
        .await
        .expect("keeping should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: neither was kept
    assert!(catalog.on("copy_loom").await.is_empty());
    assert_eq!(
        catalog
            .subjects
            .known(&a_copy("copy_loom"))
            .await
            .expect("asking should succeed"),
        None
    );
}

#[macro_export]
macro_rules! catalog_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::catalog_conformance_case!(
            $workbench,
            a_subject_s_invitations_are_listed_newest_first_withdrawn_ones_last_and_deleted_ones_not
        );
        $crate::catalog_conformance_case!($workbench, a_version_heard_late_changes_nothing);
        $crate::catalog_conformance_case!(
            $workbench,
            the_invitations_withdrawn_or_deleted_before_a_time_are_found_no_more_than_asked
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_invitation_forgotten_is_not_listed_again_and_its_tombstone_goes_once_old
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_subject_is_known_as_last_told_until_it_is_gone_and_a_late_word_brings_it_not_back
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_subjects_closed_before_a_time_are_found_and_none_open_without_end
        );
        $crate::catalog_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
    };
}
