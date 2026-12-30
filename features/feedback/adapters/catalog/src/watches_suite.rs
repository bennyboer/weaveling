use eventsourcing::AccountId;
use feedback_core::{CatalogError, FeedbackId, ReadingCopyLink, Subject, WatchCatalog};
use transactions::Tried;

use crate::workbench::Committing;

impl<C: WatchCatalog> Committing<'_, C> {
    /// Keeps what an account watches as a whole, in a transaction of its own, as the listener does.
    async fn kept(&self, account: &str, watched: &[Subject]) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .keep(transaction, &AccountId::from(account), watched)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

async fn kept(catalog: &Committing<'_, impl WatchCatalog>, account: &str, watched: &[Subject]) {
    catalog
        .kept(account, watched)
        .await
        .expect("keeping what is watched should succeed");
}

async fn watchers_of(
    catalog: &Committing<'_, impl WatchCatalog>,
    subject: &Subject,
) -> Vec<String> {
    let mut watchers: Vec<String> = catalog
        .uncommitted()
        .watchers_of(subject)
        .await
        .expect("asking should succeed")
        .iter()
        .map(ToString::to_string)
        .collect();
    watchers.sort();

    watchers
}

fn the_copy() -> Subject {
    Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"))
}

pub async fn whoever_watches_a_subject_is_found(catalog: &Committing<'_, impl WatchCatalog>) {
    // given: ada watches the copy, and bea the copy and a thread
    let thread = Subject::Feedback(FeedbackId::generate(time::OffsetDateTime::UNIX_EPOCH));
    kept(catalog, "account_ada", &[the_copy()]).await;
    kept(catalog, "account_bea", &[the_copy(), thread.clone()]).await;

    // expect: both watch the copy, and only bea the thread
    assert_eq!(
        watchers_of(catalog, &the_copy()).await,
        ["account_ada", "account_bea"]
    );
    assert_eq!(watchers_of(catalog, &thread).await, ["account_bea"]);
}

pub async fn what_an_account_watches_is_kept_anew_as_a_whole(
    catalog: &Committing<'_, impl WatchCatalog>,
) {
    // given: ada and bea watch the copy
    kept(catalog, "account_ada", &[the_copy()]).await;
    kept(catalog, "account_bea", &[the_copy()]).await;

    // when: ada's watches are kept anew, holding nothing, and kept so again
    kept(catalog, "account_ada", &[]).await;
    kept(catalog, "account_ada", &[]).await;

    // then: only bea watches the copy
    assert_eq!(watchers_of(catalog, &the_copy()).await, ["account_bea"]);
}

pub async fn a_watch_kept_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl WatchCatalog>,
) {
    // given: ada watches the copy in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .keep(
            &mut transaction,
            &AccountId::from("account_ada"),
            &[the_copy()],
        )
        .await
        .expect("keeping should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: nobody watches the copy
    assert!(watchers_of(catalog, &the_copy()).await.is_empty());
}

pub async fn every_account_watching_is_walked_in_the_order_of_its_id_and_counted(
    catalog: &Committing<'_, impl WatchCatalog>,
) {
    // given: three accounts watching, one of them two subjects, and one watching nothing any more
    let thread = Subject::Feedback(FeedbackId::generate(time::OffsetDateTime::UNIX_EPOCH));
    kept(catalog, "account_cleo", &[the_copy()]).await;
    kept(catalog, "account_ada", &[the_copy(), thread]).await;
    kept(catalog, "account_Bea", &[the_copy()]).await;
    kept(catalog, "account_dan", &[the_copy()]).await;
    kept(catalog, "account_dan", &[]).await;

    // when: they are walked two at a time
    let first = catalog
        .uncommitted()
        .ids_after(None, 2)
        .await
        .expect("walking should succeed");
    let rest = catalog
        .uncommitted()
        .ids_after(first.last().cloned(), 2)
        .await
        .expect("walking should succeed");

    // then: each account watching comes once, in the order of its id's bytes
    assert_eq!(
        [first, rest].concat(),
        ["account_Bea", "account_ada", "account_cleo"].map(AccountId::from)
    );
    // and: the three are counted
    assert_eq!(
        catalog
            .uncommitted()
            .count()
            .await
            .expect("counting should succeed"),
        3
    );
}

macro_rules! watches_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::workbench::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::watches_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! watches_conformance_tests {
    ($workbench:ty) => {
        $crate::watches_suite::watches_conformance_case!(
            $workbench,
            every_account_watching_is_walked_in_the_order_of_its_id_and_counted
        );
        $crate::watches_suite::watches_conformance_case!(
            $workbench,
            whoever_watches_a_subject_is_found
        );
        $crate::watches_suite::watches_conformance_case!(
            $workbench,
            what_an_account_watches_is_kept_anew_as_a_whole
        );
        $crate::watches_suite::watches_conformance_case!(
            $workbench,
            a_watch_kept_in_a_transaction_that_is_dropped_is_gone
        );
    };
}

pub(crate) use {watches_conformance_case, watches_conformance_tests};
