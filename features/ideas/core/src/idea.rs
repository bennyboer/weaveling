use std::fmt::{self, Display, Formatter};

use eventsourcing::{
    Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event, EventMetadata,
    EventName, Version,
};
use thiserror::Error;
use time::OffsetDateTime;

use crate::id::IdeaId;
use crate::title::IdeaTitle;

pub const KIND: AggregateType = AggregateType::of("idea");

impl From<&IdeaId> for AggregateId {
    fn from(id: &IdeaId) -> Self {
        AggregateId::from(id.to_string())
    }
}

const CAPTURED: EventName = EventName::of("CAPTURED");
const RETITLED: EventName = EventName::of("RETITLED");
const DISCARDED: EventName = EventName::of("DISCARDED");
const TRASHED: EventName = EventName::of("TRASHED");
const RESTORED: EventName = EventName::of("RESTORED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectLink(String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdeaCommand {
    Capture {
        project: ProjectLink,
        title: IdeaTitle,
    },
    Retitle(IdeaTitle),
    Trash {
        until: OffsetDateTime,
    },
    Restore,
    Purge,
    Discard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdeaEvent {
    Captured {
        project: ProjectLink,
        title: IdeaTitle,
    },
    Retitled(IdeaTitle),
    /// The idea went into the trash until the time given. It keeps the title it had.
    Trashed {
        title: IdeaTitle,
        until: OffsetDateTime,
    },
    Restored,
    Discarded,
    Snapshotted {
        project: ProjectLink,
        title: IdeaTitle,
        discarded: bool,
        trashed_until: Option<OffsetDateTime>,
    },
}

/// Personal data: its title, which someone wrote.
/// Kept to show the idea in its project.
/// Cleaned up: someone deletes it, which puts it into the trash.
/// `purge-the-ideas-trash` discards it once its time in the trash is over.
/// `discard-ideas-of-deleted-project` discards it when its project is deleted.
/// `forget-ended-ideas` forgets its events, and with them its title, 90 days after it was discarded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Idea {
    project: ProjectLink,
    title: IdeaTitle,
    discarded: bool,
    trashed_until: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum IdeaError {
    #[error("an idea must be captured before anything else can happen to it")]
    NotCapturedYet,
    #[error("an idea cannot be captured twice")]
    AlreadyCaptured,
    #[error("a discarded idea accepts no changes")]
    Discarded,
    #[error("an idea in the trash accepts no changes but being restored or purged")]
    Trashed,
    #[error("an idea not in the trash cannot be restored or purged")]
    NotTrashed,
}

impl ProjectLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for ProjectLink {
    fn from(given: String) -> Self {
        Self(given)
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

impl Idea {
    pub fn project(&self) -> &ProjectLink {
        &self.project
    }

    pub fn title(&self) -> &IdeaTitle {
        &self.title
    }

    pub fn is_discarded(&self) -> bool {
        self.discarded
    }

    /// Whether the idea lies in the trash.
    pub fn is_trashed(&self) -> bool {
        self.trashed_until.is_some()
    }

    /// Until when the idea lies in the trash, if it does.
    pub fn trashed_until(&self) -> Option<OffsetDateTime> {
        self.trashed_until
    }
}

impl Event for IdeaEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Captured { .. } => CAPTURED,
            Self::Retitled { .. } => RETITLED,
            Self::Trashed { .. } => TRASHED,
            Self::Restored => RESTORED,
            Self::Discarded => DISCARDED,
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

impl Aggregate for Idea {
    type Command = IdeaCommand;
    type Event = IdeaEvent;
    type Error = IdeaError;

    const KIND: AggregateType = KIND;

    fn context(&self) -> AggregateContext {
        AggregateContext::default().with(context::PROJECT, self.project.to_string())
    }

    fn begin(command: IdeaCommand, _agent: &Agent) -> Result<Vec<IdeaEvent>, IdeaError> {
        match command {
            IdeaCommand::Capture { project, title } => {
                Ok(vec![IdeaEvent::Captured { project, title }])
            }
            _ => Err(IdeaError::NotCapturedYet),
        }
    }

    fn from_first(event: &IdeaEvent, _metadata: &EventMetadata) -> Option<Self> {
        match event {
            IdeaEvent::Captured { project, title } => Some(Self {
                project: project.clone(),
                title: title.clone(),
                discarded: false,
                trashed_until: None,
            }),
            IdeaEvent::Snapshotted {
                project,
                title,
                discarded,
                trashed_until,
            } => Some(Self {
                project: project.clone(),
                title: title.clone(),
                discarded: *discarded,
                trashed_until: *trashed_until,
            }),
            _ => None,
        }
    }

    fn decide(&self, command: IdeaCommand, _agent: &Agent) -> Result<Vec<IdeaEvent>, IdeaError> {
        if self.discarded {
            return Err(IdeaError::Discarded);
        }
        if self.is_trashed() {
            return match command {
                IdeaCommand::Trash { .. } => Ok(vec![]),
                IdeaCommand::Restore => Ok(vec![IdeaEvent::Restored]),
                IdeaCommand::Purge | IdeaCommand::Discard => Ok(vec![IdeaEvent::Discarded]),
                IdeaCommand::Capture { .. } | IdeaCommand::Retitle(_) => Err(IdeaError::Trashed),
            };
        }

        match command {
            IdeaCommand::Capture { .. } => Err(IdeaError::AlreadyCaptured),
            IdeaCommand::Retitle(to) => {
                if to == self.title {
                    return Ok(vec![]);
                }

                Ok(vec![IdeaEvent::Retitled(to)])
            }
            IdeaCommand::Trash { until } => Ok(vec![IdeaEvent::Trashed {
                title: self.title.clone(),
                until,
            }]),
            IdeaCommand::Restore | IdeaCommand::Purge => Err(IdeaError::NotTrashed),
            IdeaCommand::Discard => Ok(vec![IdeaEvent::Discarded]),
        }
    }

    fn apply(&mut self, event: &IdeaEvent, _metadata: &EventMetadata) {
        match event {
            IdeaEvent::Captured { .. } => {}
            IdeaEvent::Retitled(to) => self.title = to.clone(),
            IdeaEvent::Trashed { until, .. } => self.trashed_until = Some(*until),
            IdeaEvent::Restored => self.trashed_until = None,
            IdeaEvent::Discarded => {
                self.discarded = true;
                self.trashed_until = None;
            }
            IdeaEvent::Snapshotted {
                project,
                title,
                discarded,
                trashed_until,
            } => {
                self.project = project.clone();
                self.title = title.clone();
                self.discarded = *discarded;
                self.trashed_until = *trashed_until;
            }
        }
    }

    fn has_ended(&self) -> bool {
        self.discarded
    }

    fn snapshot(&self) -> IdeaEvent {
        IdeaEvent::Snapshotted {
            project: self.project.clone(),
            title: self.title.clone(),
            discarded: self.discarded,
            trashed_until: self.trashed_until,
        }
    }
}
