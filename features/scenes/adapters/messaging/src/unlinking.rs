use ideas_contract::{DISCARDED, IdeaEventDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use scenes_core::ScenesCore;
use transactions::Transaction;

pub struct UnlinkOnDiscardListener {
    scenes: ScenesCore,
}

impl UnlinkOnDiscardListener {
    pub fn new(scenes: ScenesCore) -> Self {
        Self { scenes }
    }
}

#[async_trait::async_trait]
impl KeptHandler for UnlinkOnDiscardListener {
    const NAME: &'static str = "unlink-discarded-idea";
    const LISTENS_TO: &'static [&'static str] = &[DISCARDED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let discarded = eventpublishing::published_in::<IdeaEventDTO>(message)?;

        Ok(self
            .scenes
            .unlink_everywhere(
                Some(transaction),
                &discarded.aggregate.id,
                message.occurred_at,
            )
            .await?)
    }
}

ideas_support::projects_of_ideas_listener!(
    RememberProjectsOfIdeasListener,
    ScenesCore,
    "scenes-remember-projects-of-ideas"
);
