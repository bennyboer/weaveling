use eventsourcing::AccountId;
use feedback_core::{CatalogError, FeedbackId, ReadingCopyLink, Subject, WatchCatalog};
use transacting::Tried;

use crate::suite::Committing;

/// A change to who watches what, each in a transaction of its own, as the core makes it.
enum Changed {
    Watched(&'static str, Subject),
    Unwatched(&'static str, Subject),
}

impl<C: WatchCatalog> Committing<'_, C> {
    async fn changed(&self, changed: &Changed) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            match changed {
                Changed::Watched(account, subject) => {
                    self.catalog
                        .watched(transaction, &AccountId::from(*account), subject)
                        .await
                }
                Changed::Unwatched(account, subject) => {
                    self.catalog
                        .unwatched(transaction, &AccountId::from(*account), subject)
                        .await
                }
            }
            .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(crate::suite::unreachable))
    }
}

async fn changed(catalog: &Committing<'_, impl WatchCatalog>, changes: Vec<Changed>) {
    for change in &changes {
        catalog
            .changed(change)
            .await
            .expect("keeping a change should succeed");
    }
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

pub async fn whoever_watches_a_subject_is_found_and_once_only(
    catalog: &Committing<'_, impl WatchCatalog>,
) {
    // given: ada and bea watch the copy, ada twice over, and bea a thread
    let thread = Subject::Feedback(FeedbackId::generate(time::OffsetDateTime::UNIX_EPOCH));
    changed(
        catalog,
        vec![
            Changed::Watched("account_ada", the_copy()),
            Changed::Watched("account_bea", the_copy()),
            Changed::Watched("account_ada", the_copy()),
            Changed::Watched("account_bea", thread.clone()),
        ],
    )
    .await;

    // expect: both watch the copy, each once, and only bea the thread
    assert_eq!(
        watchers_of(catalog, &the_copy()).await,
        ["account_ada", "account_bea"]
    );
    assert_eq!(watchers_of(catalog, &thread).await, ["account_bea"]);
}

pub async fn whoever_stopped_watching_is_found_no_more(
    catalog: &Committing<'_, impl WatchCatalog>,
) {
    // given: ada and bea watch the copy, and ada stops, and stops again
    changed(
        catalog,
        vec![
            Changed::Watched("account_ada", the_copy()),
            Changed::Watched("account_bea", the_copy()),
            Changed::Unwatched("account_ada", the_copy()),
            Changed::Unwatched("account_ada", the_copy()),
        ],
    )
    .await;

    // expect: only bea watches it
    assert_eq!(watchers_of(catalog, &the_copy()).await, ["account_bea"]);
}

pub async fn a_watch_kept_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl WatchCatalog>,
) {
    // given: ada watches the copy in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .watched(
            &mut transaction,
            &AccountId::from("account_ada"),
            &the_copy(),
        )
        .await
        .expect("keeping should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: nobody watches the copy
    assert!(watchers_of(catalog, &the_copy()).await.is_empty());
}

macro_rules! watches_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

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
            whoever_watches_a_subject_is_found_and_once_only
        );
        $crate::watches_suite::watches_conformance_case!(
            $workbench,
            whoever_stopped_watching_is_found_no_more
        );
        $crate::watches_suite::watches_conformance_case!(
            $workbench,
            a_watch_kept_in_a_transaction_that_is_dropped_is_gone
        );
    };
}

pub(crate) use {watches_conformance_case, watches_conformance_tests};
