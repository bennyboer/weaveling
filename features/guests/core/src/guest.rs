use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event,
    EventMetadata, EventName, Version,
};
use projects_contract::context;
use thiserror::Error;
use time::OffsetDateTime;

use crate::guest_name::GuestName;
use crate::id::{GuestId, GuestInvitationId};
use crate::invitation::Purpose;
use crate::secrets::AccessTokenDigest;
use crate::subject::{ProjectLink, Subject};

pub const GUEST_KIND: AggregateType = AggregateType::of("guest");

const JOINED: EventName = EventName::of("JOINED");
const ACCESS_TOKEN_RENEWED: EventName = EventName::of("ACCESS_TOKEN_RENEWED");
const RENAMED: EventName = EventName::of("RENAMED");
const SHUT_OUT: EventName = EventName::of("SHUT_OUT");
const LET_BACK_IN: EventName = EventName::of("LET_BACK_IN");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

impl From<&GuestId> for AggregateId {
    fn from(id: &GuestId) -> Self {
        AggregateId::from(id.to_string())
    }
}

/// A guest joining through an invitation: to what, in which project, through which invitation and what it was for,
/// and who joined. What the invitation was for is kept, so it still tells how they came once the invitation is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joining {
    pub invitation: GuestInvitationId,
    pub subject: Subject,
    pub project: ProjectLink,
    pub through: Purpose,
    pub who: Joiner,
}

/// Who joined: an account outside the project, as itself, or someone without an account, under a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Joiner {
    /// An account, which goes by the name it signed up with and needs no link of its own.
    Account(AccountId),
    /// Someone without an account: the name they go by, the address they left, if any,
    /// and the digest of the access token their own link ends with.
    Named {
        name: GuestName,
        email: Option<EmailAddress>,
        access_token: AccessTokenDigest,
    },
}

impl Joiner {
    /// The account that joined as itself.
    pub fn account(&self) -> Option<&AccountId> {
        match self {
            Self::Account(account) => Some(account),
            Self::Named { .. } => None,
        }
    }

    /// The name a guest without an account goes by; an account's is its own.
    pub fn name(&self) -> Option<&GuestName> {
        match self {
            Self::Named { name, .. } => Some(name),
            Self::Account(_) => None,
        }
    }

    /// The address a guest without an account left, if any.
    pub fn email(&self) -> Option<&EmailAddress> {
        match self {
            Self::Named { email, .. } => email.as_ref(),
            Self::Account(_) => None,
        }
    }

    /// The digest of the access token that lets a guest without an account in now:
    /// the one they joined with, or the last renewed.
    pub fn access_token(&self) -> Option<&AccessTokenDigest> {
        match self {
            Self::Named { access_token, .. } => Some(access_token),
            Self::Account(_) => None,
        }
    }
}

/// What a guest is admitted to, and as which account where they joined as one; told as they are shut out or let back in,
/// so whoever keeps who may read what knows whom it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admission {
    pub subject: Subject,
    pub account: Option<AccountId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestCommand {
    Join(Joining),
    /// Gives the guest a new access token, as their own link is sent again; the one before lets nobody in any more.
    RenewAccessToken(AccessTokenDigest),
    /// The guest goes by another name from now on; the name they already go by changes nothing.
    Rename(GuestName),
    /// The guest may no longer read what they joined, nor comment on it; one shut out already changes nothing.
    ShutOut,
    /// A guest shut out may read and comment again; one let in already changes nothing.
    LetBackIn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestEvent {
    Joined(Joining),
    AccessTokenRenewed(AccessTokenDigest),
    Renamed(GuestName),
    ShutOut(Admission),
    LetBackIn(Admission),
    Snapshotted {
        joined: Joining,
        joined_at: OffsetDateTime,
        shut_out_at: Option<OffsetDateTime>,
    },
}

/// Someone who joined through an invitation, to read its subject and comment on it: an account outside the project,
/// or someone without one, under their name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guest {
    joined: Joining,
    joined_at: OffsetDateTime,
    shut_out_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GuestRefused {
    #[error("a guest joins once")]
    AlreadyJoined,
    #[error("a guest joins before anything else is done as them")]
    NotJoinedYet,
    #[error("an account goes by its own name and needs no link of its own")]
    JoinedAsAccount,
}

impl Guest {
    pub fn joined(&self) -> &Joining {
        &self.joined
    }

    pub fn joined_at(&self) -> OffsetDateTime {
        self.joined_at
    }

    /// When the guest was shut out; none while they are let in.
    pub fn shut_out_at(&self) -> Option<OffsetDateTime> {
        self.shut_out_at
    }

    pub fn is_shut_out(&self) -> bool {
        self.shut_out_at.is_some()
    }

    /// What the guest is admitted to, and as which account.
    fn admission(&self) -> Admission {
        Admission {
            subject: self.joined.subject.clone(),
            account: self.joined.who.account().cloned(),
        }
    }
}

impl Event for GuestEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Joined(_) => JOINED,
            Self::AccessTokenRenewed(_) => ACCESS_TOKEN_RENEWED,
            Self::Renamed(_) => RENAMED,
            Self::ShutOut(_) => SHUT_OUT,
            Self::LetBackIn(_) => LET_BACK_IN,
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

impl Aggregate for Guest {
    type Command = GuestCommand;
    type Event = GuestEvent;
    type Error = GuestRefused;

    const KIND: AggregateType = GUEST_KIND;

    fn begin(command: GuestCommand, _agent: &Agent) -> Result<Vec<GuestEvent>, GuestRefused> {
        match command {
            GuestCommand::Join(joining) => Ok(vec![GuestEvent::Joined(joining)]),
            GuestCommand::RenewAccessToken(_)
            | GuestCommand::Rename(_)
            | GuestCommand::ShutOut
            | GuestCommand::LetBackIn => Err(GuestRefused::NotJoinedYet),
        }
    }

    fn from_first(event: &GuestEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            GuestEvent::Joined(joined) => Some(Self {
                joined: joined.clone(),
                joined_at: metadata.occurred_at,
                shut_out_at: None,
            }),
            GuestEvent::Snapshotted {
                joined,
                joined_at,
                shut_out_at,
            } => Some(Self {
                joined: joined.clone(),
                joined_at: *joined_at,
                shut_out_at: *shut_out_at,
            }),
            GuestEvent::AccessTokenRenewed(_)
            | GuestEvent::Renamed(_)
            | GuestEvent::ShutOut(_)
            | GuestEvent::LetBackIn(_) => None,
        }
    }

    fn decide(
        &self,
        command: GuestCommand,
        _agent: &Agent,
    ) -> Result<Vec<GuestEvent>, GuestRefused> {
        match (command, &self.joined.who) {
            (GuestCommand::Join(_), _) => Err(GuestRefused::AlreadyJoined),
            (GuestCommand::ShutOut, _) if self.is_shut_out() => Ok(vec![]),
            (GuestCommand::ShutOut, _) => Ok(vec![GuestEvent::ShutOut(self.admission())]),
            (GuestCommand::LetBackIn, _) if !self.is_shut_out() => Ok(vec![]),
            (GuestCommand::LetBackIn, _) => Ok(vec![GuestEvent::LetBackIn(self.admission())]),
            (GuestCommand::RenewAccessToken(_) | GuestCommand::Rename(_), Joiner::Account(_)) => {
                Err(GuestRefused::JoinedAsAccount)
            }
            (GuestCommand::RenewAccessToken(access_token), Joiner::Named { .. }) => {
                Ok(vec![GuestEvent::AccessTokenRenewed(access_token)])
            }
            (GuestCommand::Rename(name), Joiner::Named { name: going_by, .. })
                if &name == going_by =>
            {
                Ok(vec![])
            }
            (GuestCommand::Rename(name), Joiner::Named { .. }) => {
                Ok(vec![GuestEvent::Renamed(name)])
            }
        }
    }

    fn apply(&mut self, event: &GuestEvent, metadata: &EventMetadata) {
        match event {
            GuestEvent::Joined(_) => {}
            GuestEvent::ShutOut(_) => self.shut_out_at = Some(metadata.occurred_at),
            GuestEvent::LetBackIn(_) => self.shut_out_at = None,
            GuestEvent::AccessTokenRenewed(renewed) => {
                if let Joiner::Named { access_token, .. } = &mut self.joined.who {
                    *access_token = renewed.clone();
                }
            }
            GuestEvent::Renamed(renamed) => {
                if let Joiner::Named { name, .. } = &mut self.joined.who {
                    *name = renamed.clone();
                }
            }
            GuestEvent::Snapshotted {
                joined,
                joined_at,
                shut_out_at,
            } => {
                self.joined = joined.clone();
                self.joined_at = *joined_at;
                self.shut_out_at = *shut_out_at;
            }
        }
    }

    fn snapshot(&self) -> GuestEvent {
        GuestEvent::Snapshotted {
            joined: self.joined.clone(),
            joined_at: self.joined_at,
            shut_out_at: self.shut_out_at,
        }
    }

    fn context(&self) -> AggregateContext {
        AggregateContext::default().with(context::PROJECT, self.joined.project.to_string())
    }
}
