use async_trait::async_trait;
use comments_core::{CommentsCore, KnownProjectGuestLink, ReadingCopyLink, WithTheirComments};
use eventsourcing::{AccountId, Agent, GuestId};
use guests_contract::{
    FORGOTTEN, GuestEventDTO, JOINED, JoinerDTO, KnownProjectGuestEventDTO, RENAMED,
    SHUT_OUT_SETTLED, SubjectDTO, context, known_project_guest, purpose,
};
use inbox::{EffectHandler, KeptHandler};
use messaging::{Failure, Message};
use time::OffsetDateTime;
use transactions::Transaction;

guests_support::guest_access_listener!(
    LetGuestsCommentListener,
    CommentsCore,
    "comments-let-guests-in"
);

/// Keeps the name each guest without an account goes by, as they joined and as they were renamed since,
/// and forgets it once the guests forget them.
pub struct RememberGuestNamesListener {
    comments: CommentsCore,
}

impl RememberGuestNamesListener {
    pub fn new(comments: CommentsCore) -> Self {
        Self { comments }
    }
}

#[async_trait]
impl KeptHandler for RememberGuestNamesListener {
    const NAME: &'static str = "comments-remember-guest-names";
    const LISTENS_TO: &'static [&'static str] = &[JOINED, RENAMED, FORGOTTEN];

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
                    .comments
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
            .comments
            .remember_guest_name(Some(transaction), &guest, &name, version)
            .await?)
    }
}

/// Keeps whom their project knows the guests as, and whether they consent to be told of mentions by mail,
/// as the guests tell it, and forgets them as the guests do; consents to other purposes are not the comments feature's.
pub struct RememberKnownProjectGuestsListener {
    comments: CommentsCore,
}

impl RememberKnownProjectGuestsListener {
    pub fn new(comments: CommentsCore) -> Self {
        Self { comments }
    }
}

#[async_trait]
impl KeptHandler for RememberKnownProjectGuestsListener {
    const NAME: &'static str = "comments-remember-known-project-guests";
    const LISTENS_TO: &'static [&'static str] = &[
        known_project_guest::JOINED,
        known_project_guest::CONSENT_GIVEN,
        known_project_guest::CONSENT_WITHDRAWN,
        known_project_guest::LEFT,
        known_project_guest::FORGOTTEN,
    ];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<KnownProjectGuestEventDTO>(message)?;
        let known = KnownProjectGuestLink::from(told.aggregate.id);
        let version = told.aggregate.version;
        let within = Some(transaction);

        match told.event.body {
            KnownProjectGuestEventDTO::Joined { guest } => {
                let since = crate::guests::known_since_in(message)?;
                self.comments
                    .remember_guest_known_as(within, &known, &GuestId::from(guest), since, version)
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
                let since = crate::guests::known_since_in(message)?;
                self.comments
                    .let_go_of_guest_known_as(within, &known, &GuestId::from(guest), since, version)
                    .await?;
            }
            KnownProjectGuestEventDTO::Contacted | KnownProjectGuestEventDTO::Renamed => {}
            KnownProjectGuestEventDTO::Forgotten => {
                self.comments
                    .forget_known_project_guest(within, &known, message.occurred_at)
                    .await?;
            }
        }

        Ok(())
    }
}

impl RememberKnownProjectGuestsListener {
    /// Keeps whether whom a project knows consents to be told of mentions by mail, as the message tells it;
    /// a consent to any other purpose is not the comments feature's, and changes nothing.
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

        let since = crate::guests::known_since_in(message)?;

        Ok(self
            .comments
            .remember_consent_to_mentions(within, known, consents, since, version)
            .await?)
    }
}

/// Since when the message's known project guest is known, as its context tells.
fn known_since_in(message: &Message) -> Result<OffsetDateTime, Failure> {
    eventpublishing::context_in(message)
        .get(context::KNOWN_SINCE)
        .and_then(clock::text::read)
        .ok_or_else(|| "this tells not since when they are known".into())
}

/// Drops the drafts a guest left on the copy they joined, once their shut-out settled or they were forgotten,
/// as the guests tell it.
/// The drafts are dropped in transactions of their own, outside the one the inbox notes the message in,
/// as SQLite lets only one write at a time; dropping them again changes nothing.
pub struct DropDraftsOfGuestsGoneListener {
    comments: CommentsCore,
}

impl DropDraftsOfGuestsGoneListener {
    pub fn new(comments: CommentsCore) -> Self {
        Self { comments }
    }
}

#[async_trait]
impl EffectHandler for DropDraftsOfGuestsGoneListener {
    const NAME: &'static str = "comments-drop-drafts-of-guests-gone";
    const LISTENS_TO: &'static [&'static str] = &[SHUT_OUT_SETTLED, FORGOTTEN];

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

        Ok(self.comments.drop_drafts_of_guest(&guest, &copy).await?)
    }
}

/// Erases what a guest without an account submitted, once they were forgotten asking for their comments to go,
/// as the guests tell it: each piece keeps its place, so the replies of others on it still read.
/// Forgotten keeping their comments, what they submitted keeps its words, but no longer the name they went by.
/// A guest with an account keeps what it wrote, as it wrote it as the account, which deleting the account decides:
/// nothing was written as the guest it joined as, so nothing is found to erase.
/// The guest's tombstone as a writer is laid first, so a piece of theirs heard of after the sweep is settled as theirs were.
/// The pieces are erased in transactions of their own, outside the one the inbox notes the message in,
/// as SQLite lets only one write at a time; erasing them again changes nothing.
pub struct EraseCommentsOfGuestsForgottenListener {
    comments: CommentsCore,
}

impl EraseCommentsOfGuestsForgottenListener {
    pub fn new(comments: CommentsCore) -> Self {
        Self { comments }
    }
}

#[async_trait]
impl EffectHandler for EraseCommentsOfGuestsForgottenListener {
    const NAME: &'static str = "comments-erase-comments-of-guests-forgotten";
    const LISTENS_TO: &'static [&'static str] = &[FORGOTTEN];

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let GuestEventDTO::Forgotten { delete_comments } = told.event.body else {
            return Err("this tells of no guest forgotten".into());
        };
        let guest = GuestId::from(told.aggregate.id);
        let with_their_comments = if delete_comments {
            WithTheirComments::Erase
        } else {
            WithTheirComments::Keep
        };
        self.comments
            .lay_tombstone_of_writer(
                None,
                &Agent::Guest(guest.clone()),
                with_their_comments,
                message.occurred_at,
            )
            .await?;
        if !delete_comments {
            return Ok(self.comments.forget_name_in_submissions_of(&guest).await?);
        }

        Ok(self
            .comments
            .erase_comments_of(&Agent::Guest(guest))
            .await?)
    }
}
