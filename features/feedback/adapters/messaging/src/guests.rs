use async_trait::async_trait;
use eventsourcing::{AccountId, Agent, GuestId};
use feedback_core::{FeedbackCore, KnownProjectGuestLink, ReadingCopyLink};
use guests_contract::{
    FORGOTTEN, GuestEventDTO, JOINED, JoinerDTO, KnownProjectGuestEventDTO, RENAMED,
    SHUT_OUT_SETTLED, SubjectDTO, context, known_project_guest, purpose,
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
            GuestEventDTO::Forgotten => {
                if told.context.contains_key(context::ACCOUNT) {
                    return Ok(());
                }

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
                    .known_project_guest_joined(within, &known, &GuestId::from(guest), at)
                    .await?;
            }
            KnownProjectGuestEventDTO::ConsentGiven { purpose } => {
                self.consented(within, &known, &purpose, true, message, version)
                    .await?;
            }
            KnownProjectGuestEventDTO::ConsentWithdrawn { purpose } => {
                self.consented(within, &known, &purpose, false, message, version)
                    .await?;
            }
            KnownProjectGuestEventDTO::Left { guest } => {
                self.feedback
                    .known_project_guest_left(within, &known, &GuestId::from(guest))
                    .await?;
            }
            KnownProjectGuestEventDTO::Contacted => {}
            KnownProjectGuestEventDTO::Forgotten => {
                self.feedback
                    .known_project_guest_forgotten(within, &known, at)
                    .await?;
            }
        }

        Ok(())
    }
}

impl RememberKnownProjectGuestsListener {
    /// Keeps whether whom a project knows consents to be told of mentions by mail, as the message tells it;
    /// a consent to any other purpose is not the feedback's, and changes nothing.
    async fn consented(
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
            .known_project_guest_consents_to_mentions(
                within,
                known,
                consents,
                message.occurred_at,
                version,
            )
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
