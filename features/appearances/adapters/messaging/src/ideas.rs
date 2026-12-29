use appearances_core::AppearancesCore;
use ideas_contract::{DELETED, IdeaEventDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transactions::Transaction;

pub struct ForgetDeletedIdeaListener {
    appearances: AppearancesCore,
}

impl ForgetDeletedIdeaListener {
    pub fn new(appearances: AppearancesCore) -> Self {
        Self { appearances }
    }
}

#[async_trait::async_trait]
impl KeptHandler for ForgetDeletedIdeaListener {
    const NAME: &'static str = "forget-appearances-of-deleted-idea";
    const LISTENS_TO: &'static [&'static str] = &[DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let deleted = eventpublishing::published_in::<IdeaEventDTO>(message)?;

        Ok(self
            .appearances
            .forget_idea(
                Some(transaction),
                &deleted.aggregate.id,
                message.occurred_at,
            )
            .await?)
    }
}

ideas_support::projects_of_ideas_listener!(
    RememberIdeaProjectListener,
    AppearancesCore,
    "remember-project-of-idea"
);
