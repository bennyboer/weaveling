use std::collections::HashMap;

use eventsourcing::GuestId;
use feedback_core::{CatalogError, GuestCatalog, JoinedGuest, ReadingCopyLink, Subject};
use time::OffsetDateTime;
use transacting::Tried;

use crate::suite::Committing;

impl<C: GuestCatalog> Committing<'_, C> {
    pub async fn guest_joined(
        &self,
        guest: &str,
        copy: &str,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        let joined = JoinedGuest {
            subject: a_copy(copy),
            name: name.to_owned(),
        };
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .joined(transaction, &GuestId::from(guest), &joined, version)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(crate::suite::unreachable))
    }

    pub async fn guest_renamed(
        &self,
        guest: &str,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .renamed(transaction, &GuestId::from(guest), name, version)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(crate::suite::unreachable))
    }

    pub async fn guests_subject_gone(
        &self,
        copy: &str,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .subject_gone(transaction, &a_copy(copy), at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(crate::suite::unreachable))
    }

    pub async fn forget_guest_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            let forgotten = self
                .catalog
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)?;

            Ok(forgotten)
        })
        .map_err(|tried: Tried<_>| tried.answered(crate::suite::unreachable))
    }
}

fn a_copy(copy: &str) -> Subject {
    Subject::ReadingCopy(ReadingCopyLink::from(copy))
}

fn at(seconds: i64) -> OffsetDateTime {
    clock::at(seconds)
}

async fn joined(
    catalog: &Committing<'_, impl GuestCatalog>,
    guest: &str,
    copy: &str,
    name: &str,
    version: u64,
) {
    catalog
        .guest_joined(guest, copy, name, version)
        .await
        .expect("keeping a guest should succeed");
}

async fn renamed(
    catalog: &Committing<'_, impl GuestCatalog>,
    guest: &str,
    name: &str,
    version: u64,
) {
    catalog
        .guest_renamed(guest, name, version)
        .await
        .expect("renaming a guest should succeed");
}

async fn guests(
    catalog: &Committing<'_, impl GuestCatalog>,
    asked: &[&str],
) -> HashMap<GuestId, JoinedGuest> {
    let asked: Vec<GuestId> = asked.iter().map(|guest| GuestId::from(*guest)).collect();

    catalog
        .uncommitted()
        .guests(&asked)
        .await
        .expect("asking should succeed")
}

fn a_guest(guest: &str, copy: &str, name: &str) -> (GuestId, JoinedGuest) {
    (
        GuestId::from(guest),
        JoinedGuest {
            subject: a_copy(copy),
            name: name.to_owned(),
        },
    )
}

pub async fn the_guests_asked_for_are_those_who_joined(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya joined the copy for lena, and jonas the copy for otto
    joined(catalog, "guest_priya", "copy_lena", "Priya", 1).await;
    joined(catalog, "guest_jonas", "copy_otto", "Jonas", 1).await;

    // expect: each asked for is found with the copy they joined and their name, and one never heard of is not
    assert_eq!(
        guests(catalog, &["guest_priya", "guest_jonas", "guest_mallory"]).await,
        HashMap::from([
            a_guest("guest_priya", "copy_lena", "Priya"),
            a_guest("guest_jonas", "copy_otto", "Jonas"),
        ])
    );
}

pub async fn a_guest_goes_by_the_newest_name_whatever_order_it_is_heard_in(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya joined, then was renamed twice, the second renaming heard before the first
    joined(catalog, "guest_priya", "copy_lena", "Priya", 1).await;
    renamed(catalog, "guest_priya", "Priya R.", 3).await;
    renamed(catalog, "guest_priya", "P.", 2).await;
    // and: jonas renamed before his joining is heard
    renamed(catalog, "guest_jonas", "Jonas K.", 2).await;
    assert!(
        guests(catalog, &["guest_jonas"]).await.is_empty(),
        "a guest is known once the copy they joined is"
    );
    joined(catalog, "guest_jonas", "copy_lena", "Jonas", 1).await;

    // expect: each goes by the name told last, with the copy they joined
    assert_eq!(
        guests(catalog, &["guest_priya", "guest_jonas"]).await,
        HashMap::from([
            a_guest("guest_priya", "copy_lena", "Priya R."),
            a_guest("guest_jonas", "copy_lena", "Jonas K."),
        ])
    );
}

pub async fn a_guest_heard_of_again_keeps_the_subject_first_heard(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya joined the copy for lena
    joined(catalog, "guest_priya", "copy_lena", "Priya", 1).await;

    // when: she is heard of again, joining another
    joined(catalog, "guest_priya", "copy_otto", "Priya", 1).await;

    // then: she keeps the copy for lena
    assert_eq!(
        guests(catalog, &["guest_priya"]).await,
        HashMap::from([a_guest("guest_priya", "copy_lena", "Priya")])
    );
}

pub async fn a_subject_gone_forgets_its_guests_and_one_heard_of_late_is_kept_nowhere(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya joined the copy for lena, and jonas the copy for otto
    joined(catalog, "guest_priya", "copy_lena", "Priya", 1).await;
    joined(catalog, "guest_jonas", "copy_otto", "Jonas", 1).await;

    // when: the copy for lena is deleted, and lena is heard of as joining it only then
    catalog
        .guests_subject_gone("copy_lena", at(1_000))
        .await
        .expect("forgetting should succeed");
    joined(catalog, "guest_lena", "copy_lena", "Lena", 1).await;

    // then: only jonas is known
    assert_eq!(
        guests(catalog, &["guest_priya", "guest_jonas", "guest_lena"]).await,
        HashMap::from([a_guest("guest_jonas", "copy_otto", "Jonas")])
    );
}

pub async fn old_tombstones_are_let_go_the_oldest_first(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: two copies deleted, one long ago and one later
    catalog
        .guests_subject_gone("copy_lena", at(1_000))
        .await
        .expect("forgetting should succeed");
    catalog
        .guests_subject_gone("copy_otto", at(2_000))
        .await
        .expect("forgetting should succeed");

    // expect: none is let go of before its time, then one at a time, the oldest first
    assert_eq!(
        catalog
            .forget_guest_tombstones_laid_before(at(999), 10)
            .await
            .expect("forgetting should succeed"),
        0
    );
    assert_eq!(
        catalog
            .forget_guest_tombstones_laid_before(at(3_000), 1)
            .await
            .expect("forgetting should succeed"),
        1
    );
    joined(catalog, "guest_priya", "copy_lena", "Priya", 1).await;
    assert_eq!(
        guests(catalog, &["guest_priya"]).await.len(),
        1,
        "the oldest tombstone was let go of first"
    );
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya kept in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .joined(
            &mut transaction,
            &GuestId::from("guest_priya"),
            &JoinedGuest {
                subject: a_copy("copy_lena"),
                name: "Priya".to_owned(),
            },
            1,
        )
        .await
        .expect("keeping a guest should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: she is not known
    assert!(guests(catalog, &["guest_priya"]).await.is_empty());
}

macro_rules! guests_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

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
            the_guests_asked_for_are_those_who_joined
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_goes_by_the_newest_name_whatever_order_it_is_heard_in
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_heard_of_again_keeps_the_subject_first_heard
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_subject_gone_forgets_its_guests_and_one_heard_of_late_is_kept_nowhere
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            old_tombstones_are_let_go_the_oldest_first
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
    };
}

pub(crate) use {guests_conformance_case, guests_conformance_tests};
