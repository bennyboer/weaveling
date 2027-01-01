use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};

use blocks_support::{Block, BlockedBy, BlockedFrom, BlockedSubject};
use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateId, AggregateType, Event, EventMetadata, EventName,
    Version,
};
use speech::Language;
use thiserror::Error;
use time::OffsetDateTime;

use crate::id::NoticeId;
use crate::settings::{Channel, Channels, NoticeKind};

pub const KIND: AggregateType = AggregateType::of("notice");

impl From<&NoticeId> for AggregateId {
    fn from(id: &NoticeId) -> Self {
        AggregateId::from(id.to_string())
    }
}

const NOTED: EventName = EventName::of("NOTED");
const DISMISSED: EventName = EventName::of("DISMISSED");
const DELIVERED: EventName = EventName::of("DELIVERED");
const NOT_DELIVERED: EventName = EventName::of("NOT_DELIVERED");
const DELIVERY_CLAIMED: EventName = EventName::of("DELIVERY_CLAIMED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectLink(String);

/// A comment, as the comments feature names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommentLink(String);

/// An invitation of guests, as the guests feature names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GuestInvitationLink(String);

/// A reading copy, as the readings feature names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReadingCopyLink(String);

/// A submission of comments, as the comments feature names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SubmissionLink(String);

/// A guest without an account, as the guests feature names them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GuestLink(String);

/// An invitation into the instance or into a project, as the invitations feature names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InvitationLink(String);

/// What an invitation is into: the instance, or a project as which role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitedInto {
    Instance,
    Project { project: ProjectLink, role: Role },
}

/// What is shared with an account: which it is, and how it was named and until when it was open for comments
/// when it was shared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shared {
    pub what: Sharable,
    pub name: String,
    pub open_until: Option<OffsetDateTime>,
}

/// What may be shared with an account: for now a reading copy.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Sharable {
    ReadingCopy(ReadingCopyLink),
}

/// What a notice leads to, besides its project. Once the subject is gone, so are the notices about it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Subject {
    Comment(CommentLink),
    GuestInvitation(GuestInvitationLink),
    Invitation(InvitationLink),
}

/// What a notice is about that may be gone: a subject that ended, or a guest who asked to be forgotten.
/// What is gone leaves a tombstone, so no notice about it is noted, mailed or listed any more.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Gone {
    Subject(Subject),
    Guest(GuestLink),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Author,
    Reader,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    RoleChanged {
        project: ProjectLink,
        role: Role,
        by: Option<AccountId>,
    },
    /// Someone mentioned the account in a comment, given or replied.
    /// For an account that reads it as a guest, from outside the project, what is shared with it to read it in.
    Mentioned {
        project: ProjectLink,
        comment: CommentLink,
        by: AccountId,
        as_guest_in: Option<Sharable>,
        quote: Option<Quote>,
    },
    /// Someone mentioned a guest without an account in a comment on what they joined, named as it was then.
    /// It is only ever mailed to the address the guest left, with the one-time token that signs them in once.
    GuestMentioned {
        guest: GuestLink,
        project: ProjectLink,
        comment: CommentLink,
        subject_name: String,
        token: String,
        by: Option<AccountId>,
        quote: Option<Quote>,
    },
    /// Someone shared something of a project with the account, by a link made for its address or for the account.
    /// The token is the end of that link, so the notice can lead to it; the link may ask a password.
    /// The forget token forgets whoever a link made for an address was meant for; only the mail tells it.
    /// A link made for an account has none, as an account is no guest to forget.
    SharedWithYou {
        project: ProjectLink,
        shared: Shared,
        invitation: GuestInvitationLink,
        token: String,
        forget_token: Option<String>,
        asks_password: bool,
        by: Option<AccountId>,
        /// Whether the link was made for the account, picked by its name, whose address is then never told.
        for_account: bool,
    },
    /// A notice for someone else, about what the account did, could not be delivered to them.
    /// It comes to the account alone, by the bell, so it reaches them another way; `to` is whom it was for.
    NotDelivered { to: Undelivered, about: Box<About> },
    /// Someone left comments on something the account watches, a reading copy of a project:
    /// one submission of theirs, counting its comments there.
    CommentsGiven {
        project: ProjectLink,
        on: Sharable,
        submission: SubmissionLink,
        comments: u32,
        by: Option<AccountId>,
        by_a_guest: Option<GuestGiver>,
    },
    /// Someone replied in a thread the account watches, on a comment of a project it wrote or replied to:
    /// one reply of theirs. It goes with the comment its thread replies to.
    /// For an account that reads it as a guest, from outside the project, what is shared with it to read it in.
    Replied {
        project: ProjectLink,
        thread: CommentLink,
        submission: SubmissionLink,
        by: Option<AccountId>,
        by_a_guest: Option<GuestGiver>,
        as_guest_in: Option<Sharable>,
    },
    /// The address was invited into the instance or into a project, by a link ending with the token.
    /// It is only ever mailed: an invitation into a project waits in the account's bell anyway,
    /// and one into the instance is only ever for an address that belongs to no account.
    Invited {
        into: InvitedInto,
        invitation: InvitationLink,
        token: String,
        by: Option<AccountId>,
        /// Whether it was made for the account, picked by its name, whose address is then never told.
        for_account: bool,
    },
}

/// Whoever gave comments as a guest to its project, as a notice of it names them:
/// a guest without an account by the name they went by as they gave it, where it is known,
/// and an account outside the project by none, as the notice's `by` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestGiver {
    pub name: Option<String>,
}

/// Whom a notice could not reach, as the account that acted is told: the address it was to go to,
/// or the account it picked by its name, never that account's address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undelivered {
    Address(EmailAddress),
    Account(AccountId),
}

/// Whom a notice is for: an account, or a bare address that belongs to none.
/// A bare address is only ever mailed, in the language it is told, and kept only until its mail went out or could not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recipient {
    Account(AccountId),
    Address {
        email: EmailAddress,
        language: Language,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeCommand {
    Note {
        recipient: Recipient,
        about: Box<About>,
        channels: Channels,
    },
    Dismiss,
    /// Claims the delivery by one of its channels before it is tried, once for each channel.
    /// Only the first claim is taken, so a second sender finds it claimed and tries nothing.
    ClaimDelivery {
        channel: Channel,
    },
    /// Records whether the notice reached its account by one of its channels, once for each channel.
    RecordDelivery {
        channel: Channel,
        delivered: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeEvent {
    Noted {
        recipient: Recipient,
        about: About,
        channels: Channels,
    },
    Dismissed,
    /// Someone is about to try a channel, such as sending its mail, and nobody else may.
    DeliveryClaimed {
        channel: Channel,
    },
    /// It went out by a channel, such as its mail being sent.
    Delivered {
        channel: Channel,
    },
    /// It could not go out by a channel: for mail, the instance mails nothing,
    /// the account's address is not known, or sending failed.
    NotDelivered {
        channel: Channel,
    },
    Snapshotted {
        recipient: Recipient,
        about: About,
        channels: Channels,
        noted_at: OffsetDateTime,
        dismissed_at: Option<OffsetDateTime>,
        claimed: BTreeSet<Channel>,
        deliveries: BTreeMap<Channel, bool>,
    },
}

/// Personal data: whom it is for, an account or a bare email address.
/// It may also name who acted, a guest's name, or an address mail did not reach,
/// and hold the token of a link it leads to.
/// Kept to tell its recipient, by the bell or by mail.
/// Cleaned up: one for a bare address is only mailed, so `mail-notice` forgets it
/// as soon as its mail went out or could not; what it told stays only in what is told instead,
/// without the token of its link.
/// `forget-old-notices` forgets one 30 days after it was dismissed.
/// It forgets one never dismissed after 90 days, and one of a deleted project.
/// `forget-notices-of-deleted-account` forgets every notice of a deleted account.
/// `forget-notices-of-deleted-comments` forgets the notices about deleted comments.
/// `forget-notices-of-ended-invitation` forgets those about an ended invitation.
/// `forget-notices-of-ended-guest-invitation` does the same for an invitation of guests.
/// `forget-notices-of-forgotten-guest` forgets those for a guest who asked to be forgotten.
/// Each of them forgets the notice's events and the messages it published too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    recipient: Recipient,
    about: About,
    channels: Channels,
    noted_at: OffsetDateTime,
    dismissed_at: Option<OffsetDateTime>,
    claimed: BTreeSet<Channel>,
    deliveries: BTreeMap<Channel, bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NoticeError {
    #[error("a notice must be noted before it can be dismissed")]
    NotNotedYet,
    #[error("a notice is noted once")]
    AlreadyNoted,
    #[error("a notice goes out only by its own channels")]
    NotItsChannel,
}

impl Role {
    /// The role as its name is told: on the wire, and to the words of the mails.
    pub fn name(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Author => "author",
            Self::Reader => "reader",
        }
    }
}

impl ProjectLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ProjectLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for ProjectLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl CommentLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for CommentLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for CommentLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl SubmissionLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for SubmissionLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for SubmissionLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl ReadingCopyLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ReadingCopyLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for ReadingCopyLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl GuestLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for GuestLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for GuestLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl InvitationLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for InvitationLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for InvitationLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl GuestInvitationLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for GuestInvitationLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for GuestInvitationLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl About {
    pub fn project(&self) -> Option<&ProjectLink> {
        match self {
            Self::RoleChanged { project, .. }
            | Self::Mentioned { project, .. }
            | Self::GuestMentioned { project, .. }
            | Self::SharedWithYou { project, .. }
            | Self::CommentsGiven { project, .. }
            | Self::Replied { project, .. }
            | Self::Invited {
                into: InvitedInto::Project { project, .. },
                ..
            } => Some(project),
            Self::NotDelivered { about, .. } => about.project(),
            Self::Invited {
                into: InvitedInto::Instance,
                ..
            } => None,
        }
    }

    /// The kind it is of, as its account chooses the channels of it;
    /// none for one nobody chooses them for, which comes by the bell.
    /// An invitation into the instance is never noted for an account, so it has no kind.
    pub fn kind(&self) -> Option<NoticeKind> {
        match self {
            Self::RoleChanged { .. } => Some(NoticeKind::RoleChanged),
            Self::Mentioned { .. } => Some(NoticeKind::Mentioned),
            Self::SharedWithYou { .. } => Some(NoticeKind::SharedWithYou),
            Self::CommentsGiven { .. } => Some(NoticeKind::CommentsGiven),
            Self::Replied { .. } => Some(NoticeKind::Replied),
            Self::Invited {
                into: InvitedInto::Project { .. },
                ..
            } => Some(NoticeKind::InvitedToProject),
            Self::NotDelivered { .. }
            | Self::GuestMentioned { .. }
            | Self::Invited {
                into: InvitedInto::Instance,
                ..
            } => None,
        }
    }

    /// What it leads to besides its project, if anything.
    pub fn subject(&self) -> Option<Subject> {
        match self {
            Self::RoleChanged { .. } | Self::CommentsGiven { .. } => None,
            Self::Mentioned {
                comment: comments, ..
            }
            | Self::GuestMentioned {
                comment: comments, ..
            }
            | Self::Replied {
                thread: comments, ..
            } => Some(Subject::Comment(comments.clone())),
            Self::SharedWithYou { invitation, .. } => {
                Some(Subject::GuestInvitation(invitation.clone()))
            }
            Self::NotDelivered { about, .. } => about.subject(),
            Self::Invited { invitation, .. } => Some(Subject::Invitation(invitation.clone())),
        }
    }

    /// The guest without an account it is for, if it is for one.
    pub fn guest(&self) -> Option<&GuestLink> {
        match self {
            Self::GuestMentioned { guest, .. } => Some(guest),
            Self::RoleChanged { .. }
            | Self::Mentioned { .. }
            | Self::SharedWithYou { .. }
            | Self::CommentsGiven { .. }
            | Self::Replied { .. }
            | Self::Invited { .. }
            | Self::NotDelivered { .. } => None,
        }
    }

    /// What the account whose doing a notice tells of is told when the notice did not reach whom it was for.
    /// It keeps what the notice told, but no token of a link that went with it:
    /// telling what did not arrive needs no way into the link.
    pub fn not_delivered(to: Undelivered, about: About) -> Self {
        let told = match about {
            Self::SharedWithYou {
                project,
                shared,
                invitation,
                asks_password,
                by,
                for_account,
                ..
            } => Self::SharedWithYou {
                project,
                shared,
                invitation,
                token: String::new(),
                forget_token: None,
                asks_password,
                by,
                for_account,
            },
            Self::Invited {
                into,
                invitation,
                by,
                for_account,
                ..
            } => Self::Invited {
                into,
                invitation,
                token: String::new(),
                by,
                for_account,
            },
            Self::GuestMentioned {
                guest,
                project,
                comment: comments,
                subject_name,
                by,
                quote,
                ..
            } => Self::GuestMentioned {
                guest,
                project,
                comment: comments,
                subject_name,
                token: String::new(),
                by,
                quote,
            },
            told @ (Self::RoleChanged { .. }
            | Self::Mentioned { .. }
            | Self::CommentsGiven { .. }
            | Self::Replied { .. }
            | Self::NotDelivered { .. }) => told,
        };

        Self::NotDelivered {
            to,
            about: Box::new(told),
        }
    }

    /// The account whose doing it tells of, if any.
    /// None for one that could not be delivered, as it tells of no one's doing.
    pub fn by(&self) -> Option<&AccountId> {
        match self {
            Self::RoleChanged { by, .. }
            | Self::GuestMentioned { by, .. }
            | Self::SharedWithYou { by, .. }
            | Self::CommentsGiven { by, .. }
            | Self::Replied { by, .. }
            | Self::Invited { by, .. } => by.as_ref(),
            Self::Mentioned { by, .. } => Some(by),
            Self::NotDelivered { .. } => None,
        }
    }

    /// The block that would keep it from whoever blocks, as given:
    /// an invitation into a project and what a project shares are blocked from inviting;
    /// nothing else is ever blocked.
    pub fn blocked_as(&self, by: BlockedBy) -> Option<Block> {
        let project = match self {
            Self::Invited {
                into: InvitedInto::Project { project, .. },
                ..
            }
            | Self::SharedWithYou { project, .. } => project,
            Self::RoleChanged { .. }
            | Self::Mentioned { .. }
            | Self::GuestMentioned { .. }
            | Self::CommentsGiven { .. }
            | Self::Replied { .. }
            | Self::NotDelivered { .. }
            | Self::Invited {
                into: InvitedInto::Instance,
                ..
            } => return None,
        };

        Some(Block {
            by,
            subject: BlockedSubject::Project(project.to_string()),
            from: BlockedFrom::Inviting,
        })
    }

    /// Whether the account whose doing it tells of learns when it could not reach a bare address.
    /// A guest's mention does not, as telling it would show a member the address the guest left.
    pub fn undelivered_is_told(&self) -> bool {
        match self {
            Self::GuestMentioned { .. } => false,
            Self::RoleChanged { .. }
            | Self::Mentioned { .. }
            | Self::SharedWithYou { .. }
            | Self::CommentsGiven { .. }
            | Self::Replied { .. }
            | Self::NotDelivered { .. }
            | Self::Invited { .. } => true,
        }
    }

    pub fn accounts(&self) -> Vec<&AccountId> {
        match self {
            Self::RoleChanged { by, .. }
            | Self::SharedWithYou { by, .. }
            | Self::CommentsGiven { by, .. }
            | Self::Replied { by, .. }
            | Self::Invited { by, .. } => by.iter().collect(),
            Self::GuestMentioned { by, quote, .. } => by
                .iter()
                .chain(quote.iter().flat_map(Quote::accounts))
                .collect(),
            Self::Mentioned { by, quote, .. } => [by]
                .into_iter()
                .chain(quote.iter().flat_map(Quote::accounts))
                .collect(),
            Self::NotDelivered { to, about } => match to {
                Undelivered::Account(account) => {
                    [account].into_iter().chain(about.accounts()).collect()
                }
                Undelivered::Address(_) => about.accounts(),
            },
        }
    }

    /// Whether it tells of something made for its account, picked by its name, so its address is never told.
    pub fn is_for_an_account_picked(&self) -> bool {
        matches!(
            self,
            Self::Invited {
                for_account: true,
                ..
            } | Self::SharedWithYou {
                for_account: true,
                ..
            }
        )
    }
}

/// What a mention quotes, as it was when the comment was given, cut short:
/// the passage its thread is on, if any, and what the comment said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    pub passage: Option<String>,
    pub said: Vec<Quoted>,
}

/// A stretch of a comment quoted: text, an account mentioned, or a guest mentioned,
/// by the name they joined with where it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quoted {
    Text(String),
    Account(AccountId),
    Guest(Option<String>),
}

impl Quote {
    /// The accounts it mentions, to be named in the mail.
    pub fn accounts(&self) -> impl Iterator<Item = &AccountId> {
        self.said.iter().filter_map(|stretch| match stretch {
            Quoted::Account(account) => Some(account),
            Quoted::Text(_) | Quoted::Guest(_) => None,
        })
    }
}

impl Notice {
    pub fn recipient(&self) -> &Recipient {
        &self.recipient
    }

    pub fn about(&self) -> &About {
        &self.about
    }

    /// The channels it reaches its account by, as its settings were when it was noted.
    pub fn channels(&self) -> &Channels {
        &self.channels
    }

    pub fn noted_at(&self) -> OffsetDateTime {
        self.noted_at
    }

    pub fn is_dismissed(&self) -> bool {
        self.dismissed_at.is_some()
    }

    pub fn dismissed_at(&self) -> Option<OffsetDateTime> {
        self.dismissed_at
    }

    /// Whether it went out by a channel, once that is recorded.
    pub fn delivered_by(&self, channel: Channel) -> Option<bool> {
        self.deliveries.get(&channel).copied()
    }

    /// Whether it comes by a channel that nobody has claimed or tried yet.
    /// A channel delivered on note, as the bell, never awaits.
    pub fn awaits_delivery(&self, channel: Channel) -> bool {
        self.channels.contains(&channel)
            && !self.claimed.contains(&channel)
            && !self.deliveries.contains_key(&channel)
    }

    pub fn is_for(&self, agent: &Agent) -> bool {
        matches!(
            (agent, &self.recipient),
            (Agent::Account(acting), Recipient::Account(mine)) if acting == mine
        )
    }
}

impl Event for NoticeEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Noted { .. } => NOTED,
            Self::Dismissed => DISMISSED,
            Self::DeliveryClaimed { .. } => DELIVERY_CLAIMED,
            Self::Delivered { .. } => DELIVERED,
            Self::NotDelivered { .. } => NOT_DELIVERED,
            Self::Snapshotted { .. } => SNAPSHOTTED,
        }
    }

    fn version(&self) -> Version {
        Version::ZERO
    }

    fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshotted { .. })
    }
}

impl Aggregate for Notice {
    type Command = NoticeCommand;
    type Event = NoticeEvent;
    type Error = NoticeError;

    const KIND: AggregateType = KIND;

    fn begin(command: NoticeCommand, _agent: &Agent) -> Result<Vec<NoticeEvent>, NoticeError> {
        match command {
            NoticeCommand::Note {
                recipient,
                about,
                channels,
            } => {
                let delivered: Vec<NoticeEvent> = channels
                    .iter()
                    .copied()
                    .filter(|channel| channel.is_delivered_on_note())
                    .map(|channel| NoticeEvent::Delivered { channel })
                    .collect();

                Ok([NoticeEvent::Noted {
                    recipient,
                    about: *about,
                    channels,
                }]
                .into_iter()
                .chain(delivered)
                .collect())
            }
            NoticeCommand::Dismiss
            | NoticeCommand::ClaimDelivery { .. }
            | NoticeCommand::RecordDelivery { .. } => Err(NoticeError::NotNotedYet),
        }
    }

    fn from_first(event: &NoticeEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            NoticeEvent::Noted {
                recipient,
                about,
                channels,
            } => Some(Self {
                recipient: recipient.clone(),
                about: about.clone(),
                channels: channels.clone(),
                noted_at: metadata.occurred_at,
                dismissed_at: None,
                claimed: BTreeSet::new(),
                deliveries: BTreeMap::new(),
            }),
            NoticeEvent::Snapshotted {
                recipient,
                about,
                channels,
                noted_at,
                dismissed_at,
                claimed,
                deliveries,
            } => Some(Self {
                recipient: recipient.clone(),
                about: about.clone(),
                channels: channels.clone(),
                noted_at: *noted_at,
                dismissed_at: *dismissed_at,
                claimed: claimed.clone(),
                deliveries: deliveries.clone(),
            }),
            NoticeEvent::Dismissed
            | NoticeEvent::DeliveryClaimed { .. }
            | NoticeEvent::Delivered { .. }
            | NoticeEvent::NotDelivered { .. } => None,
        }
    }

    fn decide(
        &self,
        command: NoticeCommand,
        _agent: &Agent,
    ) -> Result<Vec<NoticeEvent>, NoticeError> {
        match command {
            NoticeCommand::Note { .. } => Err(NoticeError::AlreadyNoted),
            NoticeCommand::Dismiss => {
                if self.is_dismissed() {
                    return Ok(Vec::new());
                }

                Ok(vec![NoticeEvent::Dismissed])
            }
            NoticeCommand::ClaimDelivery { channel } => {
                if !self.channels.contains(&channel) {
                    return Err(NoticeError::NotItsChannel);
                }
                if !self.awaits_delivery(channel) {
                    return Ok(Vec::new());
                }

                Ok(vec![NoticeEvent::DeliveryClaimed { channel }])
            }
            NoticeCommand::RecordDelivery { channel, delivered } => {
                if !self.channels.contains(&channel) {
                    return Err(NoticeError::NotItsChannel);
                }
                if self.deliveries.contains_key(&channel) {
                    return Ok(Vec::new());
                }

                Ok(vec![if delivered {
                    NoticeEvent::Delivered { channel }
                } else {
                    NoticeEvent::NotDelivered { channel }
                }])
            }
        }
    }

    fn apply(&mut self, event: &NoticeEvent, metadata: &EventMetadata) {
        match event {
            NoticeEvent::Noted { .. } => {}
            NoticeEvent::Dismissed => self.dismissed_at = Some(metadata.occurred_at),
            NoticeEvent::DeliveryClaimed { channel } => {
                self.claimed.insert(*channel);
            }
            NoticeEvent::Delivered { channel } => {
                self.deliveries.insert(*channel, true);
            }
            NoticeEvent::NotDelivered { channel } => {
                self.deliveries.insert(*channel, false);
            }
            NoticeEvent::Snapshotted {
                recipient,
                about,
                channels,
                noted_at,
                dismissed_at,
                claimed,
                deliveries,
            } => {
                self.recipient = recipient.clone();
                self.about = about.clone();
                self.channels = channels.clone();
                self.noted_at = *noted_at;
                self.dismissed_at = *dismissed_at;
                self.claimed = claimed.clone();
                self.deliveries = deliveries.clone();
            }
        }
    }

    fn snapshot(&self) -> NoticeEvent {
        NoticeEvent::Snapshotted {
            recipient: self.recipient.clone(),
            about: self.about.clone(),
            channels: self.channels.clone(),
            noted_at: self.noted_at,
            dismissed_at: self.dismissed_at,
            claimed: self.claimed.clone(),
            deliveries: self.deliveries.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{AggregateContext, AggregateId};

    use super::*;

    #[test]
    fn a_mention_names_whoever_wrote_it_and_every_account_its_quote_mentions() {
        // given: ada's mention, quoting a comment that mentions bo and a guest
        let about = About::Mentioned {
            project: ProjectLink::from("project_1"),
            comment: CommentLink::from("comment_1"),
            by: AccountId::from("account_ada"),
            as_guest_in: None,
            quote: Some(Quote {
                passage: None,
                said: vec![
                    Quoted::Account(AccountId::from("account_bo")),
                    Quoted::Guest(None),
                ],
            }),
        };

        // expect: ada and bo are the accounts to name
        assert_eq!(
            about.accounts(),
            [
                &AccountId::from("account_ada"),
                &AccountId::from("account_bo")
            ]
        );
    }

    #[test]
    fn what_did_not_reach_an_address_is_told_without_any_token_of_its_link() {
        // given: an invitation into a project, with the token of its link
        let invited = About::Invited {
            into: InvitedInto::Project {
                project: ProjectLink::from("project_1"),
                role: Role::Author,
            },
            invitation: InvitationLink::from("invitation_1"),
            token: "the-token".to_owned(),
            by: Some(AccountId::from("account_ada")),
            for_account: false,
        };
        let address = EmailAddress::new("lena@example.org").expect("an address is fine");

        // when: whoever invited is told it did not reach the address
        let told = About::not_delivered(Undelivered::Address(address.clone()), invited);

        // then: it tells the address and the invitation, but no token
        assert_eq!(
            told,
            About::NotDelivered {
                to: Undelivered::Address(address),
                about: Box::new(About::Invited {
                    into: InvitedInto::Project {
                        project: ProjectLink::from("project_1"),
                        role: Role::Author,
                    },
                    invitation: InvitationLink::from("invitation_1"),
                    token: String::new(),
                    by: Some(AccountId::from("account_ada")),
                    for_account: false,
                }),
            }
        );
    }

    fn at() -> EventMetadata {
        EventMetadata {
            aggregate: AggregateId::from("notice_1".to_owned()),
            kind: KIND,
            version: Version::of(1),
            occurred_at: clock::at(1_000),
            agent: Agent::System,
            context: AggregateContext::default(),
            is_snapshot: false,
        }
    }

    fn noted_by(channels: &[Channel]) -> Notice {
        Notice::from_first(
            &NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                about: About::RoleChanged {
                    project: ProjectLink::from("project_1"),
                    role: Role::Author,
                    by: None,
                },
                channels: channels.iter().copied().collect(),
            },
            &at(),
        )
        .expect("a notice begins when it is noted")
    }

    fn by_mail(delivered: bool) -> NoticeCommand {
        NoticeCommand::RecordDelivery {
            channel: Channel::Mail,
            delivered,
        }
    }

    #[test]
    fn a_notice_by_the_bell_is_delivered_to_it_as_it_is_noted_and_one_by_mail_alone_is_not() {
        // when: a notice by bell and mail, and one by mail alone, are noted
        let noting = |channels: &[Channel]| {
            Notice::begin(
                NoticeCommand::Note {
                    recipient: Recipient::Account(AccountId::from("account_bo")),
                    about: Box::new(About::RoleChanged {
                        project: ProjectLink::from("project_1"),
                        role: Role::Author,
                        by: None,
                    }),
                    channels: channels.iter().copied().collect(),
                },
                &Agent::System,
            )
            .expect("a notice begins when it is noted")
        };
        let both = noting(&[Channel::Bell, Channel::Mail]);
        let by_mail = noting(&[Channel::Mail]);

        // then: the first is delivered to the bell with being noted
        assert_eq!(
            both.last(),
            Some(&NoticeEvent::Delivered {
                channel: Channel::Bell
            })
        );
        assert_eq!(both.len(), 2);
        // and: the second is only noted, its mail still to go out
        assert_eq!(by_mail.len(), 1);
        let mut notice = noted_by(&[Channel::Bell, Channel::Mail]);
        notice.apply(&both[1], &at());
        assert_eq!(notice.delivered_by(Channel::Bell), Some(true));
        assert!(!notice.awaits_delivery(Channel::Bell));
        assert!(notice.awaits_delivery(Channel::Mail));
    }

    #[test]
    fn a_notice_by_mail_awaits_its_mail_and_records_once_whether_it_went_out() {
        // given: a notice by bell and mail
        let mut notice = noted_by(&[Channel::Bell, Channel::Mail]);
        assert!(notice.awaits_delivery(Channel::Mail));

        // when: its mail went out
        let mailed = notice.decide(by_mail(true), &Agent::System);

        // then: that is recorded for mail
        let delivered = NoticeEvent::Delivered {
            channel: Channel::Mail,
        };
        assert_eq!(mailed, Ok(vec![delivered.clone()]));
        notice.apply(&delivered, &at());
        assert_eq!(notice.delivered_by(Channel::Mail), Some(true));
        assert!(!notice.awaits_delivery(Channel::Mail));
        // and: told again, either way, nothing more is recorded
        assert_eq!(notice.decide(by_mail(true), &Agent::System), Ok(Vec::new()));
        assert_eq!(
            notice.decide(by_mail(false), &Agent::System),
            Ok(Vec::new())
        );
    }

    fn claiming_mail() -> NoticeCommand {
        NoticeCommand::ClaimDelivery {
            channel: Channel::Mail,
        }
    }

    #[test]
    fn a_mail_is_claimed_once_and_then_awaits_no_other_sender() {
        // given: a notice by mail
        let mut notice = noted_by(&[Channel::Mail]);

        // when: its mail is claimed
        let claimed = NoticeEvent::DeliveryClaimed {
            channel: Channel::Mail,
        };
        assert_eq!(
            notice.decide(claiming_mail(), &Agent::System),
            Ok(vec![claimed.clone()])
        );
        notice.apply(&claimed, &at());

        // then: it awaits no other sender
        assert!(!notice.awaits_delivery(Channel::Mail));
        // and: a second claim takes nothing
        assert_eq!(
            notice.decide(claiming_mail(), &Agent::System),
            Ok(Vec::new())
        );
        // and: the claim is kept through a snapshot
        let rebuilt =
            Notice::from_first(&notice.snapshot(), &at()).expect("a snapshot begins a notice");
        assert!(!rebuilt.awaits_delivery(Channel::Mail));
        // and: whether the claimed mail went out is still recorded
        assert_eq!(
            notice.decide(by_mail(true), &Agent::System),
            Ok(vec![NoticeEvent::Delivered {
                channel: Channel::Mail
            }])
        );
    }

    #[test]
    fn a_mail_already_tried_or_not_its_channel_is_not_claimed() {
        // given: a notice whose mail went out
        let mut mailed = noted_by(&[Channel::Mail]);
        mailed.apply(
            &NoticeEvent::Delivered {
                channel: Channel::Mail,
            },
            &at(),
        );
        // and: a notice by the bell alone
        let by_bell = noted_by(&[Channel::Bell]);

        // then: the mail that went out is not claimed again
        assert_eq!(
            mailed.decide(claiming_mail(), &Agent::System),
            Ok(Vec::new())
        );
        // and: a notice without mail cannot be claimed for it
        assert_eq!(
            by_bell.decide(claiming_mail(), &Agent::System),
            Err(NoticeError::NotItsChannel)
        );
        // and: nothing is claimed before a notice is noted
        assert_eq!(
            Notice::begin(claiming_mail(), &Agent::System),
            Err(NoticeError::NotNotedYet)
        );
    }

    #[test]
    fn a_mail_that_could_not_go_out_is_recorded_and_kept_through_a_snapshot() {
        // given: a notice by mail alone
        let mut notice = noted_by(&[Channel::Mail]);

        // when: its mail could not go out
        let undelivered = NoticeEvent::NotDelivered {
            channel: Channel::Mail,
        };
        assert_eq!(
            notice.decide(by_mail(false), &Agent::System),
            Ok(vec![undelivered.clone()])
        );
        notice.apply(&undelivered, &at());

        // then: it is kept so through a snapshot
        let rebuilt =
            Notice::from_first(&notice.snapshot(), &at()).expect("a snapshot begins a notice");
        assert_eq!(rebuilt.delivered_by(Channel::Mail), Some(false));
    }

    #[test]
    fn a_notice_goes_out_only_by_its_own_channels() {
        // given: a notice by the bell alone
        let notice = noted_by(&[Channel::Bell]);

        // then: it awaits no mail
        assert!(!notice.awaits_delivery(Channel::Mail));
        // and: recording a mail is refused
        assert_eq!(
            notice.decide(by_mail(true), &Agent::System),
            Err(NoticeError::NotItsChannel)
        );
        // and: nothing goes out before a notice is noted
        assert_eq!(
            Notice::begin(by_mail(true), &Agent::System),
            Err(NoticeError::NotNotedYet)
        );
    }
}
