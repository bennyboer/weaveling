use async_trait::async_trait;
use eventsourcing::GuestId;
use feedback_core::FeedbackCore;
use guests_contract::{GuestEventDTO, JOINED, JoinerDTO, RENAMED};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

guests_contract::guest_access_listener!(
    LetGuestsGiveFeedbackListener,
    FeedbackCore,
    "feedback-let-guests-in",
    "A guest who joined did not reach the feedback feature. They may give no feedback on the reading copy they joined."
);

/// Keeps the name each guest without an account goes by, as they joined and as they were renamed since.
pub struct RememberGuestNamesListener {
    feedback: FeedbackCore,
}

impl RememberGuestNamesListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl KeptHandler for RememberGuestNamesListener {
    const NAME: &'static str = "feedback-remember-guest-names";
    const LISTENS_TO: &'static [&'static str] = &[JOINED, RENAMED];
    const WHEN_REFUSED: &'static str = "A guest who joined, or was renamed, did not reach the feedback feature. Their feedback is named by no name, or by the name before.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let guest = GuestId::from(told.aggregate.id);
        let version = told.aggregate.version;

        let name = match told.event.body {
            GuestEventDTO::Joined {
                who: JoinerDTO::Named { name },
                ..
            }
            | GuestEventDTO::Renamed { name } => name,
            GuestEventDTO::Joined {
                who: JoinerDTO::Account { .. },
                ..
            } => return Ok(()),
            GuestEventDTO::AccessTokenRenewed
            | GuestEventDTO::ShutOut
            | GuestEventDTO::LetBackIn
            | GuestEventDTO::ShutOutSettled => {
                return Err("this tells no guest joined nor renamed".into());
            }
        };

        Ok(self
            .feedback
            .guest_named(Some(transaction), &guest, &name, version)
            .await?)
    }
}
