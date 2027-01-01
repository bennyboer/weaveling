use comments_core::{
    About, CatalogError, CommentBlock, CommentId, CommentRun, CommentText, PendingDraft,
    PendingDraftCatalog, ReadingCopyLink, ReadingCopyPlace, Visibility,
};
use eventsourcing::{AccountId, Agent};
use time::OffsetDateTime;
use transactions::Tried;

use crate::workbench::Committing;

impl<C: PendingDraftCatalog> Committing<'_, C> {
    pub async fn keep_pending(&self, draft: &PendingDraft) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .keep(transaction, draft)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_pending(&self, draft: &CommentId) -> Result<bool, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget(transaction, draft)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

fn at(seconds: i64) -> OffsetDateTime {
    clock::at(seconds)
}

/// Ada's draft on the whole of a copy, begun at a time.
fn a_draft_on(copy: &str, begun: i64) -> PendingDraft {
    PendingDraft {
        id: CommentId::generate(at(begun)),
        about: About::ReadingCopy {
            reading_copy: ReadingCopyLink::from(copy),
            place: ReadingCopyPlace::Whole,
        },
        visibility: Visibility::Members,
        text: CommentText::new(vec![CommentBlock::Paragraph(vec![CommentRun::Text {
            text: "Slow.".to_owned(),
            emphasis: false,
            strong: false,
            link: None,
        }])])
        .expect("a plain comment is fine"),
        written_by: Agent::Account(AccountId::from("account_ada")),
        written_at: at(begun),
    }
}

async fn kept(catalog: &Committing<'_, impl PendingDraftCatalog>, drafts: &[&PendingDraft]) {
    for draft in drafts {
        catalog
            .keep_pending(draft)
            .await
            .expect("keeping should succeed");
    }
}

async fn waiting_on(
    catalog: &Committing<'_, impl PendingDraftCatalog>,
    copy: &str,
) -> Vec<PendingDraft> {
    let mut transaction = catalog.begun().await;

    catalog
        .uncommitted()
        .waiting_on(&mut transaction, &ReadingCopyLink::from(copy))
        .await
        .expect("asking should succeed")
}

pub async fn a_draft_kept_in_a_transaction_waits_there_before_it_commits(
    catalog: &Committing<'_, impl PendingDraftCatalog>,
) {
    // given: a draft kept in a transaction not finished yet
    let draft = a_draft_on("copy_new", 10);
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .keep(&mut transaction, &draft)
        .await
        .expect("keeping should succeed");

    // when: the same transaction asks what waits on the copy
    let waiting = catalog
        .uncommitted()
        .waiting_on(&mut transaction, &ReadingCopyLink::from("copy_new"))
        .await
        .expect("asking should succeed");

    // then: it finds the draft, as the copy heard of in that transaction settles it
    assert_eq!(waiting, [draft]);
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl PendingDraftCatalog>,
) {
    // given: a draft kept in a transaction that is dropped
    let draft = a_draft_on("copy_new", 10);
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .keep(&mut transaction, &draft)
        .await
        .expect("keeping should succeed");
    drop(transaction);

    // then: nothing waits on the copy
    assert!(waiting_on(catalog, "copy_new").await.is_empty());
}

pub async fn the_drafts_waiting_on_a_copy_are_found_oldest_first_and_forgotten_once(
    catalog: &Committing<'_, impl PendingDraftCatalog>,
) {
    // given: two drafts on a new copy, the later kept first, and one on another
    let later = a_draft_on("copy_new", 20);
    let earlier = a_draft_on("copy_new", 10);
    let other = a_draft_on("copy_other", 15);
    kept(catalog, &[&later, &earlier, &other]).await;

    // expect: the two on the new copy wait on it, the earlier first, as kept
    assert_eq!(
        waiting_on(catalog, "copy_new").await,
        [earlier.clone(), later.clone()]
    );

    // when: the earlier is forgotten twice
    let first = catalog
        .forget_pending(&earlier.id)
        .await
        .expect("forgetting should succeed");
    let second = catalog
        .forget_pending(&earlier.id)
        .await
        .expect("forgetting should succeed");

    // then: only the first forgetting found it, and the later alone waits on the copy
    assert_eq!((first, second), (true, false));
    assert_eq!(waiting_on(catalog, "copy_new").await, [later]);
}

pub async fn a_draft_kept_is_found_by_its_id_until_it_is_forgotten(
    catalog: &Committing<'_, impl PendingDraftCatalog>,
) {
    // given: a draft kept
    let draft = a_draft_on("copy_new", 10);
    kept(catalog, &[&draft]).await;

    // expect: it is found by its id
    assert_eq!(
        catalog
            .uncommitted()
            .found(&draft.id)
            .await
            .expect("asking should succeed"),
        Some(draft.clone())
    );

    // when: it is forgotten
    catalog
        .forget_pending(&draft.id)
        .await
        .expect("forgetting should succeed");

    // then: it is found no more
    assert_eq!(
        catalog
            .uncommitted()
            .found(&draft.id)
            .await
            .expect("asking should succeed"),
        None
    );
}

pub async fn the_drafts_begun_before_a_time_are_found_oldest_first_and_no_more_than_asked(
    catalog: &Committing<'_, impl PendingDraftCatalog>,
) {
    // given: drafts begun at 30, 10 and 20 on two copies
    let latest = a_draft_on("copy_new", 30);
    let earliest = a_draft_on("copy_other", 10);
    let middle = a_draft_on("copy_new", 20);
    kept(catalog, &[&latest, &earliest, &middle]).await;

    // expect: those begun before 25 are found, the earliest first, and no more than asked
    let begun_before = |at_most| async move {
        catalog
            .uncommitted()
            .begun_before(at(25), at_most)
            .await
            .expect("asking should succeed")
    };
    assert_eq!(begun_before(10).await, [earliest.clone(), middle]);
    assert_eq!(begun_before(1).await, [earliest]);
}

macro_rules! pending_drafts_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::workbench::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::pending_drafts_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! pending_drafts_conformance_tests {
    ($workbench:ty) => {
        $crate::pending_drafts_suite::pending_drafts_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::pending_drafts_suite::pending_drafts_conformance_case!(
            $workbench,
            the_drafts_waiting_on_a_copy_are_found_oldest_first_and_forgotten_once
        );
        $crate::pending_drafts_suite::pending_drafts_conformance_case!(
            $workbench,
            a_draft_kept_is_found_by_its_id_until_it_is_forgotten
        );
        $crate::pending_drafts_suite::pending_drafts_conformance_case!(
            $workbench,
            the_drafts_begun_before_a_time_are_found_oldest_first_and_no_more_than_asked
        );
        $crate::pending_drafts_suite::pending_drafts_conformance_case!(
            $workbench,
            a_draft_kept_in_a_transaction_waits_there_before_it_commits
        );
    };
}

pub(crate) use {pending_drafts_conformance_case, pending_drafts_conformance_tests};
