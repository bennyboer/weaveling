use std::fmt::{self, Display, Formatter};

use email::AddressDigest;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateId, AggregateType, Event, EventMetadata, EventName,
    Version,
};
use thiserror::Error;

use crate::id::BlockId;

pub const KIND: AggregateType = AggregateType::of("block");

impl From<&BlockId> for AggregateId {
    fn from(id: &BlockId) -> Self {
        AggregateId::from(id.to_string())
    }
}

const BLOCKED: EventName = EventName::of("BLOCKED");
const LIFTED: EventName = EventName::of("LIFTED");
const FORGOTTEN: EventName = EventName::of("FORGOTTEN");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectLink(String);

/// Who blocks: an account, or an address without one, known only by its digest.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BlockedBy {
    Account(AccountId),
    Address(AddressDigest),
}

/// What is blocked: a project, or the instance as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BlockedSubject {
    Project(ProjectLink),
    Instance,
}

/// What it is blocked from.
/// Inviting covers both an invitation into a project and whatever the project shares;
/// mailing covers every mail someone did not ask for themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockedFrom {
    Inviting,
    Mailing,
}

/// Where a block stands: active once blocked, until lifted,
/// and once forgotten it is over for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockState {
    Active,
    Lifted,
    Forgotten,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockCommand {
    Block {
        by: BlockedBy,
        subject: BlockedSubject,
        from: BlockedFrom,
    },
    Lift,
    Forget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockEvent {
    Blocked {
        by: BlockedBy,
        subject: BlockedSubject,
        from: BlockedFrom,
    },
    Lifted,
    Forgotten,
    Snapshotted {
        by: BlockedBy,
        subject: BlockedSubject,
        from: BlockedFrom,
        state: BlockState,
    },
}

/// Personal data: who blocks, an account's id or an address's digest, beside the project they keep out.
/// Kept so the project neither invites them nor shares anything with them.
/// Cleaned up: forgotten with the account, or with the project, when either is deleted.
/// An address's block is forgotten once the address signs up, as the block becomes the account's;
/// until then it lasts as long as the project, as the address asked to stay out of it.
/// An address's block lifted 90 days ago is forgotten whole, its events and its claim,
/// by `forget-old-lifted-blocks`. The events of any other block forgotten stay in the event store.
// TODO D2: forget the stream 90 days after the block is lifted or forgotten
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    by: BlockedBy,
    subject: BlockedSubject,
    from: BlockedFrom,
    state: BlockState,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BlockError {
    #[error("a block must be made before it can be lifted or forgotten")]
    NotBlockedYet,
    #[error("a block keeps one subject out of one thing for one blocker")]
    AnotherBlock,
    #[error("only whoever blocked may change the block")]
    NotTheirs,
    #[error("a forgotten block accepts no changes")]
    Forgotten,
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

impl From<String> for ProjectLink {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl Display for ProjectLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl BlockedBy {
    /// Whether the agent may block for them, or change their block:
    /// an account for itself, and the system for anyone.
    fn may_act(&self, agent: &Agent) -> bool {
        match (agent, self) {
            (Agent::System, _) => true,
            (Agent::Account(acting), BlockedBy::Account(blocker)) => acting == blocker,
            _ => false,
        }
    }
}

impl Block {
    pub fn by(&self) -> &BlockedBy {
        &self.by
    }

    pub fn subject(&self) -> &BlockedSubject {
        &self.subject
    }

    pub fn from(&self) -> BlockedFrom {
        self.from
    }

    pub fn state(&self) -> BlockState {
        self.state
    }

    pub fn is_active(&self) -> bool {
        self.state == BlockState::Active
    }
}

impl Event for BlockEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Blocked { .. } => BLOCKED,
            Self::Lifted => LIFTED,
            Self::Forgotten => FORGOTTEN,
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

impl Aggregate for Block {
    type Command = BlockCommand;
    type Event = BlockEvent;
    type Error = BlockError;

    const KIND: AggregateType = KIND;

    fn begin(command: BlockCommand, agent: &Agent) -> Result<Vec<BlockEvent>, BlockError> {
        match command {
            BlockCommand::Block { by, subject, from } => {
                if !by.may_act(agent) {
                    return Err(BlockError::NotTheirs);
                }

                Ok(vec![BlockEvent::Blocked { by, subject, from }])
            }
            BlockCommand::Lift | BlockCommand::Forget => Err(BlockError::NotBlockedYet),
        }
    }

    fn from_first(event: &BlockEvent, _metadata: &EventMetadata) -> Option<Self> {
        match event {
            BlockEvent::Blocked { by, subject, from } => Some(Self {
                by: by.clone(),
                subject: subject.clone(),
                from: *from,
                state: BlockState::Active,
            }),
            BlockEvent::Snapshotted {
                by,
                subject,
                from,
                state,
            } => Some(Self {
                by: by.clone(),
                subject: subject.clone(),
                from: *from,
                state: *state,
            }),
            BlockEvent::Lifted | BlockEvent::Forgotten => None,
        }
    }

    fn decide(&self, command: BlockCommand, agent: &Agent) -> Result<Vec<BlockEvent>, BlockError> {
        if self.state == BlockState::Forgotten {
            return Err(BlockError::Forgotten);
        }
        if !self.by.may_act(agent) {
            return Err(BlockError::NotTheirs);
        }

        match command {
            BlockCommand::Block { by, subject, from } => {
                if by != self.by || subject != self.subject || from != self.from {
                    return Err(BlockError::AnotherBlock);
                }
                if self.state == BlockState::Lifted {
                    return Ok(vec![BlockEvent::Blocked { by, subject, from }]);
                }

                Ok(Vec::new())
            }
            BlockCommand::Lift => {
                if self.state == BlockState::Active {
                    return Ok(vec![BlockEvent::Lifted]);
                }

                Ok(Vec::new())
            }
            BlockCommand::Forget => Ok(vec![BlockEvent::Forgotten]),
        }
    }

    fn apply(&mut self, event: &BlockEvent, _metadata: &EventMetadata) {
        self.state = match event {
            BlockEvent::Blocked { .. } => BlockState::Active,
            BlockEvent::Lifted => BlockState::Lifted,
            BlockEvent::Forgotten => BlockState::Forgotten,
            BlockEvent::Snapshotted { state, .. } => *state,
        };
    }

    fn snapshot(&self) -> BlockEvent {
        BlockEvent::Snapshotted {
            by: self.by.clone(),
            subject: self.subject.clone(),
            from: self.from,
            state: self.state,
        }
    }
}
