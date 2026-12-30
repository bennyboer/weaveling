use std::sync::Arc;

use async_trait::async_trait;
use clock::Clock;
use feedback_core::FeedbackCore;
use inbox::KeptHandler;
use messaging::{Message, RoutingKey};
use outbox::{Origin, Outbox};
use rebuilds_support::{Failed, Rebuild};
use transactions::{Transactions, Tried};

use crate::cataloguing::FEEDBACK_KIND;
use crate::{CatalogueFeedbackListener, CatalogueWatchesListener};

/// The name the feedback catalog is rebuilt under.
pub const FEEDBACK_CATALOG: &str = "feedback-catalog";

/// The shape of the feedback catalog. Raise it with each change to what the catalog keeps,
/// so the catalog is rebuilt once the version runs.
pub const FEEDBACK_CATALOG_SHAPE: u32 = 0;

/// The name the list of who watches what is rebuilt under.
pub const WATCH_CATALOG: &str = "watch-catalog";

/// The shape of the list of who watches what. Raise it with each change to what the list keeps,
/// so the list is rebuilt once the version runs.
pub const WATCH_CATALOG_SHAPE: u32 = 0;

/// The feedback catalog rebuilt from the streams of the pieces.
/// A piece found about something gone, or written by a writer who is gone, is asked to be settled,
/// as the listener asks, since the listener may never have heard of it.
pub struct FeedbackCatalogRebuild {
    feedback: FeedbackCore,
    outbox: Arc<dyn Outbox>,
    transactions: Arc<dyn Transactions>,
    clock: Arc<dyn Clock>,
}

impl FeedbackCatalogRebuild {
    pub fn new(
        feedback: FeedbackCore,
        outbox: Arc<dyn Outbox>,
        transactions: Arc<dyn Transactions>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            feedback,
            outbox,
            transactions,
            clock,
        }
    }
}

#[async_trait]
impl Rebuild for FeedbackCatalogRebuild {
    fn named(&self) -> &'static str {
        FEEDBACK_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueFeedbackListener::NAME]
    }

    fn shape(&self) -> u32 {
        FEEDBACK_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.feedback.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .feedback
            .feedback_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .feedback
            .catalogued_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let catalogued = self
                .feedback
                .recatalogue(Some(&mut *transaction), id)
                .await
                .map_err(|failed| Tried::Refused(Failed::from(failed)))?;
            if let Some((routing, asked)) = crate::cataloguing::follow_up_of(catalogued, id) {
                let routing =
                    RoutingKey::parse(routing).expect("a follow-up's routing key is plain");
                self.outbox
                    .enqueue_within(
                        transaction,
                        Origin::unversioned(id, FEEDBACK_KIND),
                        &Message::opening(routing, asked, self.clock.now()),
                    )
                    .await
                    .map_err(|failed| Tried::Refused(Failed::from(failed)))?;
            }

            Ok(())
        })
        .map_err(|tried: Tried<Failed>| tried.answered(Failed::from))
    }
}

/// The list of who watches what rebuilt from the streams of the accounts' watches.
pub struct WatchCatalogRebuild {
    feedback: FeedbackCore,
}

impl WatchCatalogRebuild {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl Rebuild for WatchCatalogRebuild {
    fn named(&self) -> &'static str {
        WATCH_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueWatchesListener::NAME]
    }

    fn shape(&self) -> u32 {
        WATCH_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.feedback.catalogued_watching_account_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .feedback
            .watching_account_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .feedback
            .catalogued_watching_account_ids_after(
                after,
                usize::try_from(at_most).unwrap_or(usize::MAX),
            )
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.feedback.recatalogue_watches(id).await?)
    }
}
