use email::EmailAddress;
use eventsourcing::{
    Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event, EventMetadata,
    EventName, Version,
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
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

impl From<&GuestId> for AggregateId {
    fn from(id: &GuestId) -> Self {
        AggregateId::from(id.to_string())
    }
}

/// A guest joining through an invitation: to what, in which project, through which invitation and what it was for,
/// under which name, perhaps with an address, and the digest of their access token.
/// What the invitation was for is kept, so it still tells how they came once the invitation is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joining {
    pub invitation: GuestInvitationId,
    pub subject: Subject,
    pub project: ProjectLink,
    pub through: Purpose,
    pub name: GuestName,
    pub email: Option<EmailAddress>,
    pub access_token: AccessTokenDigest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestCommand {
    Join(Joining),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestEvent {
    Joined(Joining),
    Snapshotted {
        joined: Joining,
        joined_at: OffsetDateTime,
    },
}

/// Someone without an account who joined through an invitation, to read its subject and comment on it under their name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guest {
    joined: Joining,
    joined_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GuestRefused {
    #[error("a guest joins once")]
    AlreadyJoined,
}

impl Guest {
    pub fn joined(&self) -> &Joining {
        &self.joined
    }

    pub fn joined_at(&self) -> OffsetDateTime {
        self.joined_at
    }
}

impl Event for GuestEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Joined(_) => JOINED,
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
        }
    }

    fn from_first(event: &GuestEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            GuestEvent::Joined(joined) => Some(Self {
                joined: joined.clone(),
                joined_at: metadata.occurred_at,
            }),
            GuestEvent::Snapshotted { joined, joined_at } => Some(Self {
                joined: joined.clone(),
                joined_at: *joined_at,
            }),
        }
    }

    fn decide(
        &self,
        command: GuestCommand,
        _agent: &Agent,
    ) -> Result<Vec<GuestEvent>, GuestRefused> {
        match command {
            GuestCommand::Join(_) => Err(GuestRefused::AlreadyJoined),
        }
    }

    fn apply(&mut self, event: &GuestEvent, _metadata: &EventMetadata) {
        match event {
            GuestEvent::Joined(_) => {}
            GuestEvent::Snapshotted { joined, joined_at } => {
                self.joined = joined.clone();
                self.joined_at = *joined_at;
            }
        }
    }

    fn snapshot(&self) -> GuestEvent {
        GuestEvent::Snapshotted {
            joined: self.joined.clone(),
            joined_at: self.joined_at,
        }
    }

    fn context(&self) -> AggregateContext {
        AggregateContext::default().with(context::PROJECT, self.joined.project.to_string())
    }
}
