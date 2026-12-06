use async_trait::async_trait;
use eventsourcing::{AccountId, Agent, GuestId};
use feedback_core::{FeedbackCore, ReadingCopyLink};
use guests_contract::{
    FORGOTTEN, GuestEventDTO, JOINED, JoinerDTO, RENAMED, SHUT_OUT_SETTLED, SubjectDTO, context,
};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

guests_contract::guest_access_listener!(
    LetGuestsGiveFeedbackListener,
    FeedbackCore,
    "feedback-let-guests-in",
    "A guest who joined did not reach the feedback feature. They may give no feedback on the reading copy they joined."
);

/// Keeps the name each guest without an account goes by, as they joined and as they were renamed since,
/// and forgets it once the guests forget them.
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
    const LISTENS_TO: &'static [&'static str] = &[JOINED, RENAMED, FORGOTTEN];
    const WHEN_REFUSED: &'static str = "A guest who joined, was renamed or was forgotten did not reach the feedback feature. Their feedback is named by no name, by the name before, or still by the name of a guest forgotten.";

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
            GuestEventDTO::Forgotten if told.context.contains_key(context::ACCOUNT) => {
                return Ok(());
            }
            GuestEventDTO::Forgotten => {
                return Ok(self
                    .feedback
                    .guest_forgotten(Some(transaction), &guest, message.occurred_at)
                    .await?);
            }
            GuestEventDTO::AccessTokenRenewed
            | GuestEventDTO::ShutOut
            | GuestEventDTO::LetBackIn
            | GuestEventDTO::ShutOutSettled => {
                return Err("this tells no guest joined, renamed nor forgotten".into());
            }
        };

        Ok(self
            .feedback
            .guest_named(Some(transaction), &guest, &name, version)
            .await?)
    }
}

/// Drops the drafts a guest left on the copy they joined, once their shut-out settled, as the guests tell it.
pub struct DropDraftsOfShutOutGuestsListener {
    feedback: FeedbackCore,
}

impl DropDraftsOfShutOutGuestsListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl KeptHandler for DropDraftsOfShutOutGuestsListener {
    const NAME: &'static str = "feedback-drop-drafts-of-shut-out-guests";
    const LISTENS_TO: &'static [&'static str] = &[SHUT_OUT_SETTLED];
    const WHEN_REFUSED: &'static str = "A guest's shut-out settled, but the feedback was not told. The drafts they left on the copy they joined are kept, though nobody will ever see them.";

    async fn take_in(
        &self,
        _transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let GuestEventDTO::ShutOutSettled = told.event.body else {
            return Err("this tells of no guest's shut-out settled".into());
        };
        let subject = told
            .context
            .get(context::SUBJECT)
            .ok_or("a guest's event tells no subject in its context")?
            .parse::<SubjectDTO>()
            .map_err(|_| "a guest's event tells a subject of no known kind")?;
        let copy = match subject {
            SubjectDTO::ReadingCopy(copy) => ReadingCopyLink::from(copy.as_str()),
        };
        let guest = match told.context.get(context::ACCOUNT) {
            Some(account) => Agent::Account(AccountId::from(account.as_str())),
            None => Agent::Guest(GuestId::from(told.aggregate.id)),
        };

        Ok(self.feedback.drop_drafts_of_guest(&guest, &copy).await?)
    }
}
