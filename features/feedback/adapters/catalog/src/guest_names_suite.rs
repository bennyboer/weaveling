use std::collections::HashMap;

use eventsourcing::GuestId;
use feedback_core::{CatalogError, GuestNameCatalog};
use transacting::Tried;

use crate::suite::Committing;

impl<C: GuestNameCatalog> Committing<'_, C> {
    pub async fn guest_named(
        &self,
        guest: &str,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .named(transaction, &GuestId::from(guest), name, version)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(crate::suite::unreachable))
    }
}

async fn named(
    catalog: &Committing<'_, impl GuestNameCatalog>,
    guest: &str,
    name: &str,
    version: u64,
) {
    catalog
        .guest_named(guest, name, version)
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
        .named(&mut transaction, &GuestId::from("guest_priya"), "Priya", 1)
        .await
        .expect("keeping a guest's name should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: she is not known
    assert!(names_of(catalog, &["guest_priya"]).await.is_empty());
}

macro_rules! guest_names_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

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
    };
}

pub(crate) use {guest_names_conformance_case, guest_names_conformance_tests};
