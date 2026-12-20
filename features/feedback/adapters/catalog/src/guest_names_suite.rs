use std::collections::HashMap;

use eventsourcing::GuestId;
use feedback_core::{CatalogError, GuestNameCatalog};
use time::OffsetDateTime;
use transacting::Tried;

use crate::workbench::Committing;

impl<C: GuestNameCatalog> Committing<'_, C> {
    pub async fn remember_guest_name(
        &self,
        guest: &str,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .keep_name(transaction, &GuestId::from(guest), name, version)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

/// Forgets a guest's name at a time, in a transaction of its own, as a listener does.
async fn forgotten(
    catalog: &Committing<'_, impl GuestNameCatalog>,
    guest: &str,
    at: OffsetDateTime,
) {
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .forget(&mut transaction, &GuestId::from(guest), at)
        .await
        .expect("forgetting a guest's name should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

async fn named(
    catalog: &Committing<'_, impl GuestNameCatalog>,
    guest: &str,
    name: &str,
    version: u64,
) {
    catalog
        .remember_guest_name(guest, name, version)
        .await
        .expect("keeping a guest's name should succeed");
}

async fn names_of(
    catalog: &Committing<'_, impl GuestNameCatalog>,
    asked: &[&str],
) -> HashMap<GuestId, String> {
    let asked: Vec<GuestId> = asked.iter().map(|guest| GuestId::from(*guest)).collect();

    catalog
        .uncommitted()
        .names_of(&asked)
        .await
        .expect("asking should succeed")
}

fn a_name(guest: &str, name: &str) -> (GuestId, String) {
    (GuestId::from(guest), name.to_owned())
}

pub async fn the_guests_asked_for_are_named_as_they_were_told(
    catalog: &Committing<'_, impl GuestNameCatalog>,
) {
    // given: priya and jonas named
    named(catalog, "guest_priya", "Priya", 1).await;
    named(catalog, "guest_jonas", "Jonas", 1).await;

    // expect: each asked for is found by their name, and one never heard of is not
    assert_eq!(
        names_of(catalog, &["guest_priya", "guest_jonas", "guest_mallory"]).await,
        HashMap::from([
            a_name("guest_priya", "Priya"),
            a_name("guest_jonas", "Jonas")
        ])
    );
}

pub async fn a_guest_goes_by_the_newest_name_whatever_order_it_is_heard_in(
    catalog: &Committing<'_, impl GuestNameCatalog>,
) {
    // given: priya named as she joined, then renamed twice, the second renaming heard before the first
    named(catalog, "guest_priya", "Priya", 1).await;
    named(catalog, "guest_priya", "Priya R.", 3).await;
    named(catalog, "guest_priya", "P.", 2).await;
    // and: jonas renamed before his joining is heard
    named(catalog, "guest_jonas", "Jonas K.", 2).await;
    named(catalog, "guest_jonas", "Jonas", 1).await;

    // expect: each goes by the name told at the newest version
    assert_eq!(
        names_of(catalog, &["guest_priya", "guest_jonas"]).await,
        HashMap::from([
            a_name("guest_priya", "Priya R."),
            a_name("guest_jonas", "Jonas K.")
        ])
    );
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl GuestNameCatalog>,
) {
    // given: priya named in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .keep_name(&mut transaction, &GuestId::from("guest_priya"), "Priya", 1)
        .await
        .expect("keeping a guest's name should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: she is not known
    assert!(names_of(catalog, &["guest_priya"]).await.is_empty());
}

pub async fn a_guest_forgotten_is_named_no_more_however_late_a_name_comes(
    catalog: &Committing<'_, impl GuestNameCatalog>,
) {
    // given: priya and jonas named
    named(catalog, "guest_priya", "Priya", 1).await;
    named(catalog, "guest_jonas", "Jonas", 1).await;

    // when: priya is forgotten, and only then is her renaming heard, late
    forgotten(catalog, "guest_priya", clock::at(1_000)).await;
    named(catalog, "guest_priya", "Priya R.", 2).await;

    // then: she is named no more, and jonas still is
    assert_eq!(
        names_of(catalog, &["guest_priya", "guest_jonas"]).await,
        HashMap::from([a_name("guest_jonas", "Jonas")])
    );

    // when: the tombstones laid before a later time are let go of
    let mut transaction = catalog.begun().await;
    let let_go = catalog
        .uncommitted()
        .forget_tombstones_laid_before(&mut transaction, clock::at(2_000), 10)
        .await
        .expect("letting go should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // then: hers is let go of
    assert_eq!(let_go, 1);
}

macro_rules! guest_names_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::workbench::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::guest_names_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! guest_names_conformance_tests {
    ($workbench:ty) => {
        $crate::guest_names_suite::guest_names_conformance_case!(
            $workbench,
            the_guests_asked_for_are_named_as_they_were_told
        );
        $crate::guest_names_suite::guest_names_conformance_case!(
            $workbench,
            a_guest_goes_by_the_newest_name_whatever_order_it_is_heard_in
        );
        $crate::guest_names_suite::guest_names_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::guest_names_suite::guest_names_conformance_case!(
            $workbench,
            a_guest_forgotten_is_named_no_more_however_late_a_name_comes
        );
    };
}

pub(crate) use {guest_names_conformance_case, guest_names_conformance_tests};
