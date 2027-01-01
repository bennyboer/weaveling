use comments_core::{CatalogError, ClosedReadingCopy, DraftsDropped, ReadingCopyLink};
use eventsourcing::Version;
use readings_support::KnownReadingCopies;
use time::OffsetDateTime;
use transactions::Tried;

use crate::workbench::Committing;

/// The drafts dropped, beside the copies they were dropped from, kept in the same place.
pub(crate) trait BesideTheCopies: Sync {
    fn drafts_dropped(&self) -> &dyn DraftsDropped;

    fn copies(&self) -> &dyn KnownReadingCopies;
}

fn at(seconds: i64) -> OffsetDateTime {
    clock::at(seconds)
}

fn closed(copy: &str, closed_at: i64) -> ClosedReadingCopy {
    ClosedReadingCopy {
        copy: ReadingCopyLink::from(copy),
        closed_at: at(closed_at),
    }
}

impl<C: BesideTheCopies> Committing<'_, C> {
    async fn opened(&self, copy: &str, until: Option<i64>, version: u64) {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .copies()
                .remember_opening(
                    transaction,
                    copy,
                    "project_loom",
                    until.map(at),
                    Version::of(version),
                )
                .await
                .map_err(|failed| Tried::Refused(CatalogError::backend(failed)))?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("keeping a copy should succeed");
    }

    async fn deleted(&self, copy: &str, when: i64) {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .copies()
                .forget(transaction, copy, at(when))
                .await
                .map_err(|failed| Tried::Refused(CatalogError::backend(failed)))?;
            self.catalog
                .drafts_dropped()
                .forget(transaction, &ReadingCopyLink::from(copy))
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting a copy should succeed");
    }

    async fn tombstones_forgotten(&self) {
        transactions::retrying!(self.transactions, |transaction| {
            self.tombstones
                .forget_laid_before(transaction, at(1_000_000), 100)
                .await
                .map_err(|failed| Tried::Refused(CatalogError::backend(failed)))?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting tombstones should succeed");
    }

    async fn dropped(&self, closed: &ClosedReadingCopy) {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .drafts_dropped()
                .mark_drafts_dropped(transaction, closed)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("keeping that drafts were dropped should succeed");
    }

    async fn closed_with_drafts_left(&self, by: i64, at_most: usize) -> Vec<ClosedReadingCopy> {
        self.catalog
            .drafts_dropped()
            .closed_with_drafts_left(at(by), at_most)
            .await
            .expect("asking should succeed")
    }
}

pub async fn the_copies_closed_by_a_time_are_found_until_their_drafts_are_dropped(
    catalog: &Committing<'_, impl BesideTheCopies>,
) {
    // given: copies closing at 20 and 10, one closing at 30, one at 50, and one open without end
    catalog.opened("copy_late", Some(20), 1).await;
    catalog.opened("copy_early", Some(10), 1).await;
    catalog.opened("copy_just", Some(30), 1).await;
    catalog.opened("copy_open", Some(50), 1).await;
    catalog.opened("copy_endless", None, 1).await;

    // expect: by 30, those closed by then, the earliest first, and no more than asked
    assert_eq!(
        catalog.closed_with_drafts_left(30, 10).await,
        [
            closed("copy_early", 10),
            closed("copy_late", 20),
            closed("copy_just", 30)
        ]
    );
    assert_eq!(
        catalog.closed_with_drafts_left(30, 1).await,
        [closed("copy_early", 10)]
    );

    // when: the earliest copy's drafts are dropped
    catalog.dropped(&closed("copy_early", 10)).await;
    // then: it is found no more
    assert_eq!(
        catalog.closed_with_drafts_left(30, 10).await,
        [closed("copy_late", 20), closed("copy_just", 30)]
    );

    // when: it is extended to close again at 40
    catalog.opened("copy_early", Some(40), 2).await;
    // then: it is found again once closed again, its new drafts to be dropped too
    assert_eq!(
        catalog.closed_with_drafts_left(30, 10).await,
        [closed("copy_late", 20), closed("copy_just", 30)]
    );
    assert_eq!(
        catalog.closed_with_drafts_left(45, 10).await,
        [
            closed("copy_late", 20),
            closed("copy_just", 30),
            closed("copy_early", 40)
        ]
    );
}

pub async fn a_copy_told_anew_but_closing_at_the_same_time_has_no_drafts_left(
    catalog: &Committing<'_, impl BesideTheCopies>,
) {
    // given: a closed copy whose drafts were dropped
    catalog.opened("copy_loom", Some(10), 1).await;
    catalog.dropped(&closed("copy_loom", 10)).await;

    // when: it is told anew, still closing at the same time
    catalog.opened("copy_loom", Some(10), 2).await;

    // then: its drafts are not due again, as none were written since
    assert_eq!(catalog.closed_with_drafts_left(30, 10).await, []);
}

pub async fn a_deleted_copy_is_found_no_more_and_keeps_no_drafts_dropped(
    catalog: &Committing<'_, impl BesideTheCopies>,
) {
    // given: two closed copies, one with its drafts dropped
    catalog.opened("copy_dropped", Some(10), 1).await;
    catalog.dropped(&closed("copy_dropped", 10)).await;
    catalog.opened("copy_left", Some(20), 1).await;

    // when: both are deleted
    catalog.deleted("copy_dropped", 100).await;
    catalog.deleted("copy_left", 100).await;
    // and: one is marked as its drafts dropped after it was deleted
    catalog.dropped(&closed("copy_left", 20)).await;

    // then: neither is found
    assert_eq!(catalog.closed_with_drafts_left(30, 10).await, []);

    // when: their tombstones are forgotten, and both are heard of again, closed as before
    catalog.tombstones_forgotten().await;
    catalog.opened("copy_dropped", Some(10), 2).await;
    catalog.opened("copy_left", Some(20), 2).await;

    // then: both are found, as nothing of their drafts dropped was kept
    assert_eq!(
        catalog.closed_with_drafts_left(30, 10).await,
        [closed("copy_dropped", 10), closed("copy_left", 20)]
    );
}

pub async fn drafts_dropped_in_a_transaction_that_is_dropped_are_not_kept(
    catalog: &Committing<'_, impl BesideTheCopies>,
) {
    // given: a closed copy
    catalog.opened("copy_loom", Some(10), 1).await;

    // when: its drafts are marked dropped in a transaction that is dropped
    {
        let mut transaction = catalog.begun().await;
        catalog
            .uncommitted()
            .drafts_dropped()
            .mark_drafts_dropped(&mut transaction, &closed("copy_loom", 10))
            .await
            .expect("keeping that drafts were dropped should succeed");
    }

    // then: it is still found
    assert_eq!(
        catalog.closed_with_drafts_left(30, 10).await,
        [closed("copy_loom", 10)]
    );
}

macro_rules! drafts_dropped_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::workbench::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::drafts_dropped_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! drafts_dropped_conformance_tests {
    ($workbench:ty) => {
        $crate::drafts_dropped_suite::drafts_dropped_conformance_case!(
            $workbench,
            the_copies_closed_by_a_time_are_found_until_their_drafts_are_dropped
        );
        $crate::drafts_dropped_suite::drafts_dropped_conformance_case!(
            $workbench,
            a_copy_told_anew_but_closing_at_the_same_time_has_no_drafts_left
        );
        $crate::drafts_dropped_suite::drafts_dropped_conformance_case!(
            $workbench,
            a_deleted_copy_is_found_no_more_and_keeps_no_drafts_dropped
        );
        $crate::drafts_dropped_suite::drafts_dropped_conformance_case!(
            $workbench,
            drafts_dropped_in_a_transaction_that_is_dropped_are_not_kept
        );
    };
}

pub(crate) use drafts_dropped_conformance_case;
pub(crate) use drafts_dropped_conformance_tests;
