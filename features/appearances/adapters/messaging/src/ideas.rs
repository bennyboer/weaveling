use appearances_core::AppearancesCore;
use ideas_contract::{DISCARDED, IdeaEventDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transactions::Transaction;

pub struct ForgetDiscardedIdeaListener {
    appearances: AppearancesCore,
}

impl ForgetDiscardedIdeaListener {
    pub fn new(appearances: AppearancesCore) -> Self {
        Self { appearances }
    }
}

#[async_trait::async_trait]
impl KeptHandler for ForgetDiscardedIdeaListener {
    const NAME: &'static str = "forget-appearances-of-discarded-idea";
    const LISTENS_TO: &'static [&'static str] = &[DISCARDED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let discarded = eventpublishing::published_in::<IdeaEventDTO>(message)?;

        Ok(self
            .appearances
            .forget_idea(
                Some(transaction),
                &discarded.aggregate.id,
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
