use async_trait::async_trait;
use eventsourcing::GuestId;
use feedback_core::{FeedbackCore, JoinedGuest, ReadingCopyLink, Subject};
use guests_contract::{GuestEventDTO, JOINED, JoinerDTO, RENAMED, SubjectDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

/// Keeps the guests who joined a subject, and the name each goes by.
pub struct RememberGuestsListener {
    feedback: FeedbackCore,
}

impl RememberGuestsListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl KeptHandler for RememberGuestsListener {
    const NAME: &'static str = "feedback-remember-guests";
    const LISTENS_TO: &'static [&'static str] = &[JOINED, RENAMED];
    const WHEN_REFUSED: &'static str = "A guest who joined, or was renamed, did not reach the feedback feature. They may give no feedback, or be named by the name before.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let guest = GuestId::from(told.aggregate.id);
        let version = told.aggregate.version;

        match told.event.body {
            // TODO G7e: an account that joined gives feedback as itself.
            GuestEventDTO::Joined {
                who: JoinerDTO::Account { .. },
                ..
            } => Ok(()),
            GuestEventDTO::Joined {
                subject: SubjectDTO::ReadingCopy(copy),
                who: JoinerDTO::Named { name },
                ..
            } => Ok(self
                .feedback
                .guest_joined(
                    Some(transaction),
                    &guest,
                    &JoinedGuest {
                        subject: Subject::ReadingCopy(ReadingCopyLink::from(copy.as_str())),
                        name,
                    },
                    version,
                )
                .await?),
            GuestEventDTO::Renamed { name } => Ok(self
                .feedback
                .guest_renamed(Some(transaction), &guest, &name, version)
                .await?),
            GuestEventDTO::AccessTokenRenewed => {
                Err("this tells no guest joined nor renamed".into())
            }
        }
    }
}
