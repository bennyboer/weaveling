use async_trait::async_trait;
use eventsourcing::{AccountId, Agent, GuestId};
use feedback_core::{FeedbackCore, KnownProjectGuestLink, ReadingCopyLink};
use guests_contract::{
    FORGOTTEN, GuestEventDTO, JOINED, JoinerDTO, KnownProjectGuestEventDTO, RENAMED,
    SHUT_OUT_SETTLED, SubjectDTO, context, known_project_guest, purpose,
};
use inbox::{EffectHandler, KeptHandler};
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
            GuestEventDTO::Forgotten { .. } => {
                if told.context.contains_key(context::ACCOUNT) {
                    return Ok(());
                }

                return Ok(self
                    .feedback
                    .forget_guest_name(Some(transaction), &guest, message.occurred_at)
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
            .remember_guest_name(Some(transaction), &guest, &name, version)
            .await?)
    }
}

/// Keeps whom their project knows the guests as, and whether they consent to be told of mentions by mail,
/// as the guests tell it, and forgets them as the guests do; consents to other purposes are not the feedback's.
pub struct RememberKnownProjectGuestsListener {
    feedback: FeedbackCore,
}

impl RememberKnownProjectGuestsListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl KeptHandler for RememberKnownProjectGuestsListener {
    const NAME: &'static str = "feedback-remember-known-project-guests";
    const LISTENS_TO: &'static [&'static str] = &[
        known_project_guest::JOINED,
        known_project_guest::CONSENT_GIVEN,
        known_project_guest::CONSENT_WITHDRAWN,
        known_project_guest::LEFT,
        known_project_guest::FORGOTTEN,
    ];
    const WHEN_REFUSED: &'static str = "Whom a project knows as its guest joined, consented, left or was forgotten, but the feedback feature was not told. A guest may be offered to mention though they withdrew their consent, or not offered though they gave it.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<KnownProjectGuestEventDTO>(message)?;
        let known = KnownProjectGuestLink::from(told.aggregate.id);
        let (at, version) = (message.occurred_at, told.aggregate.version);
        let within = Some(transaction);

        match told.event.body {
            KnownProjectGuestEventDTO::Joined { guest } => {
                self.feedback
                    .remember_guest_known_as(within, &known, &GuestId::from(guest), at)
                    .await?;
            }
            KnownProjectGuestEventDTO::ConsentGiven { purpose } => {
                self.remember_consent(within, &known, &purpose, true, message, version)
                    .await?;
            }
            KnownProjectGuestEventDTO::ConsentWithdrawn { purpose } => {
                self.remember_consent(within, &known, &purpose, false, message, version)
                    .await?;
            }
            KnownProjectGuestEventDTO::Left { guest } => {
                self.feedback
                    .let_go_of_guest_known_as(within, &known, &GuestId::from(guest))
                    .await?;
            }
            KnownProjectGuestEventDTO::Contacted | KnownProjectGuestEventDTO::Renamed => {}
            KnownProjectGuestEventDTO::Forgotten => {
                self.feedback
                    .forget_known_project_guest(within, &known, at)
                    .await?;
            }
        }

        Ok(())
    }
}

impl RememberKnownProjectGuestsListener {
    /// Keeps whether whom a project knows consents to be told of mentions by mail, as the message tells it;
    /// a consent to any other purpose is not the feedback's, and changes nothing.
    async fn remember_consent(
        &self,
        within: Option<&mut Transaction>,
        known: &KnownProjectGuestLink,
        purpose: &str,
        consents: bool,
        message: &Message,
        version: u64,
    ) -> Result<(), Failure> {
        if purpose != purpose::MENTIONS_BY_MAIL {
            return Ok(());
        }

        Ok(self
            .feedback
            .remember_consent_to_mentions(within, known, consents, message.occurred_at, version)
            .await?)
    }
}

/// Drops the drafts a guest left on the copy they joined, once their shut-out settled or they were forgotten,
/// as the guests tell it.
/// The drafts are dropped in transactions of their own, outside the one the inbox notes the message in,
/// as SQLite lets only one write at a time; dropping them again changes nothing.
pub struct DropDraftsOfGuestsGoneListener {
    feedback: FeedbackCore,
}

impl DropDraftsOfGuestsGoneListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl EffectHandler for DropDraftsOfGuestsGoneListener {
    const NAME: &'static str = "feedback-drop-drafts-of-guests-gone";
    const LISTENS_TO: &'static [&'static str] = &[SHUT_OUT_SETTLED, FORGOTTEN];
    const WHEN_REFUSED: &'static str = "A guest's shut-out settled, or they were forgotten, but the feedback was not told. The drafts they left on the copy they joined are kept, though nobody will ever see them.";

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let (GuestEventDTO::ShutOutSettled | GuestEventDTO::Forgotten { .. }) = told.event.body
        else {
            return Err("this tells of no guest whose shut-out settled, nor one forgotten".into());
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

/// Erases what a guest without an account submitted, once they were forgotten asking for their comments to go,
/// as the guests tell it: each piece keeps its place, so the replies of others on it still read.
/// Forgotten keeping their comments, what they submitted keeps its words, but no longer the name they went by.
/// A guest with an account keeps what it wrote, as it wrote it as the account, which deleting the account decides:
/// nothing was written as the guest it joined as, so nothing is found to erase.
/// The pieces are erased in transactions of their own, outside the one the inbox notes the message in,
/// as SQLite lets only one write at a time; erasing them again changes nothing.
pub struct EraseCommentsOfGuestsForgottenListener {
    feedback: FeedbackCore,
}

impl EraseCommentsOfGuestsForgottenListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl EffectHandler for EraseCommentsOfGuestsForgottenListener {
    const NAME: &'static str = "feedback-erase-comments-of-guests-forgotten";
    const LISTENS_TO: &'static [&'static str] = &[FORGOTTEN];
    const WHEN_REFUSED: &'static str = "A guest was forgotten asking for their comments to be deleted, but the feedback was not told. What they gave still says what they wrote, without their name.";

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let GuestEventDTO::Forgotten { delete_comments } = told.event.body else {
            return Err("this tells of no guest forgotten".into());
        };
        let guest = GuestId::from(told.aggregate.id);
        if !delete_comments {
            return Ok(self.feedback.forget_name_in_submissions_of(&guest).await?);
        }

        Ok(self
            .feedback
            .erase_comments_of(&Agent::Guest(guest))
            .await?)
    }
}
