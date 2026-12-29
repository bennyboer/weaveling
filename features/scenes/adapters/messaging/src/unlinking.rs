use ideas_contract::{DELETED, IdeaEventDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use scenes_core::ScenesCore;
use transactions::Transaction;

pub struct UnlinkOnDeleteListener {
    scenes: ScenesCore,
}

impl UnlinkOnDeleteListener {
    pub fn new(scenes: ScenesCore) -> Self {
        Self { scenes }
    }
}

#[async_trait::async_trait]
impl KeptHandler for UnlinkOnDeleteListener {
    const NAME: &'static str = "unlink-deleted-idea";
    const LISTENS_TO: &'static [&'static str] = &[DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let deleted = eventpublishing::published_in::<IdeaEventDTO>(message)?;

        Ok(self
            .scenes
            .unlink_everywhere(
                Some(transaction),
                &deleted.aggregate.id,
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
