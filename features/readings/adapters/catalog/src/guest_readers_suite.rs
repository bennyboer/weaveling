use eventsourcing::GuestId;
use readings_core::{CatalogError, GuestReaderCatalog, ReadingCopyId};
use transacting::Tried;

use crate::suite::Committing;

impl<C: GuestReaderCatalog> Committing<'_, C> {
    pub async fn let_read(
        &self,
        guest: &GuestId,
        copy: &ReadingCopyId,
    ) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .let_read(transaction, guest, copy)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(crate::suite::unreachable))
    }

    pub async fn forget_readers_of(&self, copy: &ReadingCopyId) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget_readers_of(transaction, copy)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(crate::suite::unreachable))
    }
}

fn a_copy(made_at: i64) -> ReadingCopyId {
    ReadingCopyId::generate(clock::at(made_at))
}

async fn let_read(
    catalog: &Committing<'_, impl GuestReaderCatalog>,
    guest: &str,
    copy: &ReadingCopyId,
) {
    catalog
        .let_read(&GuestId::from(guest), copy)
        .await
        .expect("letting read should succeed");
}

async fn readable_by(
    catalog: &Committing<'_, impl GuestReaderCatalog>,
    guest: &str,
) -> Option<ReadingCopyId> {
    catalog
        .uncommitted()
        .readable_by(&GuestId::from(guest))
        .await
        .expect("asking should succeed")
}

pub async fn a_guest_reads_the_copy_they_joined_and_one_never_heard_of_reads_none(
    catalog: &Committing<'_, impl GuestReaderCatalog>,
) {
    // given: priya joined one copy, and jonas another
    let (loom, weft) = (a_copy(1_000), a_copy(2_000));
    let_read(catalog, "guest_priya", &loom).await;
    let_read(catalog, "guest_jonas", &weft).await;

    // then: each reads the copy they joined
    assert_eq!(readable_by(catalog, "guest_priya").await, Some(loom));
    assert_eq!(readable_by(catalog, "guest_jonas").await, Some(weft));
    // and: a guest never heard of reads none
    assert_eq!(readable_by(catalog, "guest_mallory").await, None);
}

pub async fn a_guest_heard_again_keeps_the_copy_they_joined(
    catalog: &Committing<'_, impl GuestReaderCatalog>,
) {
    // given: priya joined a copy
    let loom = a_copy(1_000);
    let_read(catalog, "guest_priya", &loom).await;

    // when: she is heard of again, with another copy
    let_read(catalog, "guest_priya", &a_copy(2_000)).await;

    // then: she still reads the one she joined
    assert_eq!(readable_by(catalog, "guest_priya").await, Some(loom));
}

pub async fn a_deleted_copy_s_guests_are_forgotten_and_others_kept(
    catalog: &Committing<'_, impl GuestReaderCatalog>,
) {
    // given: priya and jonas joined one copy, and lena another
    let (loom, weft) = (a_copy(1_000), a_copy(2_000));
    for guest in ["guest_priya", "guest_jonas"] {
        let_read(catalog, guest, &loom).await;
    }
    let_read(catalog, "guest_lena", &weft).await;

    // when: the first copy's guests are forgotten, as it is deleted
    catalog
        .forget_readers_of(&loom)
        .await
        .expect("forgetting should succeed");

    // then: priya and jonas read nothing, and lena still reads hers
    assert_eq!(readable_by(catalog, "guest_priya").await, None);
    assert_eq!(readable_by(catalog, "guest_jonas").await, None);
    assert_eq!(readable_by(catalog, "guest_lena").await, Some(weft));
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl GuestReaderCatalog>,
) {
    // given: priya let read in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .let_read(
            &mut transaction,
            &GuestId::from("guest_priya"),
            &a_copy(1_000),
        )
        .await
        .expect("letting read should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: she reads nothing
    assert_eq!(readable_by(catalog, "guest_priya").await, None);
}

macro_rules! guest_readers_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::guest_readers_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! guest_readers_conformance_tests {
    ($workbench:ty) => {
        $crate::guest_readers_suite::guest_readers_conformance_case!(
            $workbench,
            a_guest_reads_the_copy_they_joined_and_one_never_heard_of_reads_none
        );
        $crate::guest_readers_suite::guest_readers_conformance_case!(
            $workbench,
            a_guest_heard_again_keeps_the_copy_they_joined
        );
        $crate::guest_readers_suite::guest_readers_conformance_case!(
            $workbench,
            a_deleted_copy_s_guests_are_forgotten_and_others_kept
        );
        $crate::guest_readers_suite::guest_readers_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
    };
}

pub(crate) use {guest_readers_conformance_case, guest_readers_conformance_tests};
