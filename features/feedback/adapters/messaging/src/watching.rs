use async_trait::async_trait;
use eventsourcing::AccountId;
use feedback_contract::{STOPPED_WATCHING, WATCHED, WatchesEventDTO};
use feedback_core::FeedbackCore;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

/// Keeps who watches what in the list as each account's watches leave it, read back from them,
/// apart from the transaction they changed in.
pub struct CatalogueWatchesListener {
    feedback: FeedbackCore,
}

impl CatalogueWatchesListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl KeptHandler for CatalogueWatchesListener {
    const NAME: &'static str = "catalogue-watches";
    const LISTENS_TO: &'static [&'static str] = &[WATCHED, STOPPED_WATCHING];
    const WHEN_REFUSED: &'static str =
        "Someone started or stopped watching, but the list of who watches what does not show it.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<WatchesEventDTO>(message)?;
        let account = AccountId::from(told.aggregate.id.as_str());
        self.feedback
            .catalogue_watches(Some(transaction), &account)
            .await?;

        Ok(())
    }
}
