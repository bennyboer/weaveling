use crate::context::AggregateContext;
use messaging::{Message, RoutingKey};
use thiserror::Error;
use time::OffsetDateTime;

use crate::agent::Agent;
use crate::aggregate::{Aggregate, AggregateId, AggregateType};
use crate::event::{Event, EventName, Recorded};
use crate::metadata::EventMetadata;
use crate::patch::Patch;
use crate::version::Version;

pub const SAMPLE: AggregateType = AggregateType::of("sample");
pub const CREATED: EventName = EventName::of("CREATED");

pub const BEFORE_DESCRIPTIONS: Version = Version::ZERO;
pub const BEFORE_KINDS: Version = Version::of(1);
pub const TITLE_UPDATED: EventName = EventName::of("TITLE_UPDATED");
pub const DESCRIPTION_UPDATED: EventName = EventName::of("DESCRIPTION_UPDATED");
pub const DELETED: EventName = EventName::of("DELETED");
pub const RESTORED: EventName = EventName::of("RESTORED");
pub const CORRECTED: EventName = EventName::of("CORRECTED");
pub const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");
pub const SHELVED: EventName = EventName::of("SHELVED");

#[derive(Clone)]
pub enum SampleCommand {
    Create { title: String, description: String },
    UpdateTitle(String),
    UpdateDescription(String),
    Rewrite { title: String, description: String },
    Delete,
    Restore,
    Shelve(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleKind {
    Ordinary,
    Remarkable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SampleEvent {
    CreatedBeforeDescriptions {
        title: String,
    },
    CreatedBeforeKinds {
        title: String,
        description: String,
    },
    Created {
        title: String,
        description: String,
        kind: SampleKind,
    },
    TitleUpdated(String),
    DescriptionUpdated(String),
    Corrected(String),
    Deleted,
    Restored,
    Shelved(String),
    Snapshotted {
        title: String,
        description: String,
        deleted: bool,
        shelf: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub title: String,
    pub description: String,
    pub kind: SampleKind,
    pub deleted: bool,
    pub shelf: Option<String>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SampleError {
    #[error("a sample must be created before anything else can happen to it")]
    NotCreatedYet,
    #[error("a sample cannot be created twice")]
    AlreadyCreated,
    #[error("a deleted sample accepts no commands but to be restored")]
    Deleted,
    #[error("only a deleted sample can be restored")]
    NotDeleted,
}

impl Event for SampleEvent {
    fn name(&self) -> EventName {
        match self {
            Self::CreatedBeforeDescriptions { .. }
            | Self::CreatedBeforeKinds { .. }
            | Self::Created { .. } => CREATED,
            Self::TitleUpdated(_) => TITLE_UPDATED,
            Self::DescriptionUpdated(_) => DESCRIPTION_UPDATED,
            Self::Corrected(_) => CORRECTED,
            Self::Deleted => DELETED,
            Self::Restored => RESTORED,
            Self::Shelved(_) => SHELVED,
            Self::Snapshotted { .. } => SNAPSHOTTED,
        }
    }

    fn version(&self) -> Version {
        match self {
            Self::CreatedBeforeDescriptions { .. } => BEFORE_DESCRIPTIONS,
            Self::CreatedBeforeKinds { .. } => BEFORE_KINDS,
            _ => BEFORE_KINDS.next(),
        }
    }

    fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshotted { .. })
    }

    fn is_publishable(&self) -> bool {
        !self.is_snapshot() && !matches!(self, Self::Corrected(_))
    }
}

impl Aggregate for Sample {
    type Command = SampleCommand;
    type Event = SampleEvent;
    type Error = SampleError;

    const KIND: AggregateType = SAMPLE;

    fn context(&self) -> AggregateContext {
        match &self.shelf {
            Some(shelf) => AggregateContext::default().with("shelf", shelf.clone()),
            None => AggregateContext::default(),
        }
    }

    fn begin(command: SampleCommand, _agent: &Agent) -> Result<Vec<SampleEvent>, SampleError> {
        match command {
            SampleCommand::Create { title, description } => Ok(vec![SampleEvent::Created {
                title,
                description,
                kind: SampleKind::Ordinary,
            }]),
            _ => Err(SampleError::NotCreatedYet),
        }
    }

    fn from_first(event: &SampleEvent, _metadata: &EventMetadata) -> Option<Self> {
        match event {
            SampleEvent::Created {
                title,
                description,
                kind,
            } => Some(Self {
                title: title.clone(),
                description: description.clone(),
                kind: *kind,
                deleted: false,
                shelf: None,
            }),
            SampleEvent::Snapshotted {
                title,
                description,
                deleted,
                shelf,
            } => Some(Self {
                title: title.clone(),
                description: description.clone(),
                kind: SampleKind::Ordinary,
                deleted: *deleted,
                shelf: shelf.clone(),
            }),
            _ => None,
        }
    }

    fn decide(
        &self,
        command: SampleCommand,
        _agent: &Agent,
    ) -> Result<Vec<SampleEvent>, SampleError> {
        if self.deleted {
            return match command {
                SampleCommand::Restore => Ok(vec![SampleEvent::Restored]),
                _ => Err(SampleError::Deleted),
            };
        }

        match command {
            SampleCommand::Create { .. } => Err(SampleError::AlreadyCreated),
            SampleCommand::UpdateTitle(title) => Ok(vec![SampleEvent::TitleUpdated(title)]),
            SampleCommand::UpdateDescription(description) => {
                Ok(vec![SampleEvent::DescriptionUpdated(description)])
            }
            SampleCommand::Rewrite { title, description } => Ok(vec![
                SampleEvent::TitleUpdated(title),
                SampleEvent::DescriptionUpdated(description),
            ]),
            SampleCommand::Delete => Ok(vec![SampleEvent::Deleted]),
            SampleCommand::Restore => Err(SampleError::NotDeleted),
            SampleCommand::Shelve(shelf) => {
                if self.shelf.as_ref() == Some(&shelf) {
                    return Ok(Vec::new());
                }

                Ok(vec![SampleEvent::Shelved(shelf)])
            }
        }
    }

    fn apply(&mut self, event: &SampleEvent, _metadata: &EventMetadata) {
        match event {
            SampleEvent::CreatedBeforeDescriptions { .. }
            | SampleEvent::CreatedBeforeKinds { .. }
            | SampleEvent::Created { .. } => {}
            SampleEvent::TitleUpdated(title) => self.title = title.clone(),
            SampleEvent::DescriptionUpdated(description) => self.description = description.clone(),
            SampleEvent::Corrected(title) => self.title = title.clone(),
            SampleEvent::Deleted => self.deleted = true,
            SampleEvent::Restored => self.deleted = false,
            SampleEvent::Shelved(shelf) => self.shelf = Some(shelf.clone()),
            SampleEvent::Snapshotted {
                title,
                description,
                deleted,
                shelf,
            } => {
                self.title = title.clone();
                self.description = description.clone();
                self.deleted = *deleted;
                self.shelf = shelf.clone();
            }
        }
    }

    fn patches() -> Vec<Patch<SampleEvent>> {
        vec![
            Patch::from(CREATED, BEFORE_KINDS, |event| match event {
                SampleEvent::CreatedBeforeKinds { title, description } => SampleEvent::Created {
                    title,
                    description,
                    kind: SampleKind::Ordinary,
                },
                already => already,
            }),
            Patch::from(CREATED, BEFORE_DESCRIPTIONS, |event| match event {
                SampleEvent::CreatedBeforeDescriptions { title } => {
                    SampleEvent::CreatedBeforeKinds {
                        title,
                        description: String::new(),
                    }
                }
                already => already,
            }),
        ]
    }

    fn has_ended(&self) -> bool {
        self.deleted
    }

    fn snapshot(&self) -> SampleEvent {
        SampleEvent::Snapshotted {
            title: self.title.clone(),
            description: self.description.clone(),
            deleted: self.deleted,
            shelf: self.shelf.clone(),
        }
    }
}

pub fn a_sample() -> AggregateId {
    AggregateId::from("sample_1")
}

pub fn stamped(aggregate: &AggregateId, version: u64) -> EventMetadata {
    EventMetadata {
        aggregate: aggregate.clone(),
        kind: SAMPLE,
        version: Version::of(version),
        agent: Agent::System,
        occurred_at: OffsetDateTime::UNIX_EPOCH,
        is_snapshot: false,
        context: AggregateContext::default(),
    }
}

pub fn recorded(aggregate: &AggregateId, events: Vec<SampleEvent>) -> Vec<Recorded<SampleEvent>> {
    events
        .into_iter()
        .enumerate()
        .map(|(counted, event)| {
            let mut metadata = stamped(aggregate, counted as u64 + 1);
            metadata.is_snapshot = event.is_snapshot();

            Recorded { event, metadata }
        })
        .collect()
}

pub fn replay(stream: &[Recorded<SampleEvent>]) -> Option<Sample> {
    let (first, rest) = stream.split_first()?;
    let mut sample = Sample::from_first(&first.event, &first.metadata)?;

    for entry in rest {
        sample.apply(&entry.event, &entry.metadata);
    }

    Some(sample)
}

pub fn message_for(happened: &Recorded<SampleEvent>) -> Option<Message> {
    if !happened.event.is_publishable() {
        return None;
    }

    let routing = format!(
        "sample.{}",
        happened.event.name().as_str().to_ascii_lowercase()
    );

    Some(Message::opening(
        RoutingKey::parse(&routing).expect("an event name holds no wildcards"),
        serde_json::json!({ "version": happened.metadata.version.count() }),
        happened.metadata.occurred_at,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_created_sample() -> Sample {
        replay(&recorded(
            &a_sample(),
            vec![SampleEvent::Created {
                title: "The Loom".to_owned(),
                description: "A silent machine.".to_owned(),
                kind: SampleKind::Ordinary,
            }],
        ))
        .expect("the creation event gives birth")
    }

    #[test]
    fn nothing_becomes_something_only_through_a_creation_command() {
        // when: nothing is told to create
        let from_first = Sample::begin(
            SampleCommand::Create {
                title: "The Loom".to_owned(),
                description: "A silent machine.".to_owned(),
            },
            &Agent::System,
        );

        // then: it is created
        assert_eq!(
            from_first,
            Ok(vec![SampleEvent::Created {
                title: "The Loom".to_owned(),
                description: "A silent machine.".to_owned(),
                kind: SampleKind::Ordinary,
            }])
        );
    }

    #[test]
    fn a_command_other_than_creation_cannot_start_a_stream() {
        // when: nothing is told anything but to create
        let refused = Sample::begin(
            SampleCommand::UpdateTitle("The Silent Loom".to_owned()),
            &Agent::System,
        );

        // then: it is refused as not created yet
        assert_eq!(refused, Err(SampleError::NotCreatedYet));
    }

    #[test]
    fn only_a_creation_or_snapshot_event_gives_birth() {
        // given: a stamp for the first event
        let metadata = stamped(&a_sample(), 0);

        // then: a deletion gives birth to nothing
        assert!(Sample::from_first(&SampleEvent::Deleted, &metadata).is_none());
        // and: nor does a retitling
        assert!(
            Sample::from_first(
                &SampleEvent::TitleUpdated("The Silent Loom".to_owned()),
                &metadata
            )
            .is_none()
        );
    }

    #[test]
    fn a_stream_replays_into_the_state_it_describes() {
        // when: a creation and a retitling are replayed
        let sample = replay(&recorded(
            &a_sample(),
            vec![
                SampleEvent::Created {
                    title: "The Loom".to_owned(),
                    description: "A silent machine.".to_owned(),
                    kind: SampleKind::Ordinary,
                },
                SampleEvent::TitleUpdated("The Silent Loom".to_owned()),
            ],
        ))
        .expect("the stream begins with a creation event");

        // then: the sample is as they describe
        assert_eq!(sample.title, "The Silent Loom");
        assert_eq!(sample.description, "A silent machine.");
        assert!(!sample.deleted);
    }

    #[test]
    fn a_stream_that_does_not_begin_with_a_creation_event_replays_into_nothing() {
        // given: a stream beginning with a retitling
        let orphaned = recorded(
            &a_sample(),
            vec![SampleEvent::TitleUpdated("Adrift".to_owned())],
        );

        // then: it replays into nothing
        assert!(replay(&orphaned).is_none());
    }

    #[test]
    fn one_command_may_emit_several_events() {
        // when: a created sample is told to rewrite itself
        let decided = a_created_sample().decide(
            SampleCommand::Rewrite {
                title: "The Silent Loom".to_owned(),
                description: "It remembers.".to_owned(),
            },
            &Agent::System,
        );

        // then: it decides on two events
        assert_eq!(
            decided,
            Ok(vec![
                SampleEvent::TitleUpdated("The Silent Loom".to_owned()),
                SampleEvent::DescriptionUpdated("It remembers.".to_owned()),
            ])
        );
    }

    #[test]
    fn a_description_changes_without_disturbing_the_title() {
        // given: a created sample
        let mut sample = a_created_sample();
        // when: it is told a new description and takes what it decided
        let decided = sample
            .decide(
                SampleCommand::UpdateDescription("It remembers.".to_owned()),
                &Agent::System,
            )
            .expect("a live sample accepts a new description");

        for event in &decided {
            sample.apply(event, &stamped(&a_sample(), 1));
        }

        // then: its description is new
        assert_eq!(sample.description, "It remembers.");
        // and: its title is as it was
        assert_eq!(sample.title, "The Loom");
    }

    #[test]
    fn what_exists_cannot_be_created_again() {
        // when: a created sample is told to create
        let refused = a_created_sample().decide(
            SampleCommand::Create {
                title: "Another".to_owned(),
                description: "Entirely".to_owned(),
            },
            &Agent::System,
        );

        // then: it is refused as created already
        assert_eq!(refused, Err(SampleError::AlreadyCreated));
    }

    #[test]
    fn a_deleted_aggregate_refuses_every_command() {
        // given: a deleted sample
        let mut sample = a_created_sample();
        sample.apply(&SampleEvent::Deleted, &stamped(&a_sample(), 1));

        // then: it refuses a retitling
        assert_eq!(
            sample.decide(
                SampleCommand::UpdateTitle("Too late".to_owned()),
                &Agent::System
            ),
            Err(SampleError::Deleted)
        );
        // and: a deletion
        assert_eq!(
            sample.decide(SampleCommand::Delete, &Agent::System),
            Err(SampleError::Deleted)
        );
    }

    #[test]
    fn a_snapshot_event_declares_itself_a_snapshot() {
        // expect: a sample's snapshot says it is one, by name too
        assert!(a_created_sample().snapshot().is_snapshot());
        assert_eq!(a_created_sample().snapshot().name(), SNAPSHOTTED);
    }

    #[test]
    fn a_snapshot_replays_into_exactly_the_state_it_came_from() {
        // given: a sample retitled and deleted
        let mut sample = a_created_sample();
        sample.apply(
            &SampleEvent::TitleUpdated("The Silent Loom".to_owned()),
            &stamped(&a_sample(), 1),
        );
        sample.apply(&SampleEvent::Deleted, &stamped(&a_sample(), 2));

        // when: it is snapshotted and restored from the snapshot
        let snapshot = sample.snapshot();
        let restored = Sample::from_first(&snapshot, &stamped(&a_sample(), 3))
            .expect("a snapshot gives birth");

        // then: it is restored as it was
        assert_eq!(restored, sample);
    }

    #[test]
    fn a_snapshot_found_mid_stream_replaces_whatever_came_before() {
        // given: a created sample
        let mut sample = a_created_sample();
        // when: a snapshot of another state is applied to it
        sample.apply(
            &SampleEvent::Snapshotted {
                title: "Elsewhere".to_owned(),
                description: "Entirely".to_owned(),
                deleted: true,
                shelf: None,
            },
            &stamped(&a_sample(), 1),
        );

        // then: it is in the snapshot's state
        assert_eq!(sample.title, "Elsewhere");
        assert_eq!(sample.description, "Entirely");
        assert!(sample.deleted);
    }

    #[test]
    fn snapshots_are_taken_by_default() {
        // expect: a sample is snapshotted every hundred events
        assert_eq!(a_created_sample().snapshot_after(), Some(100));
    }

    #[test]
    fn an_event_knows_its_own_name() {
        // expect: an event names itself
        assert_eq!(SampleEvent::Deleted.name(), DELETED);
        assert_eq!(
            SampleEvent::TitleUpdated("x".to_owned()).name(),
            TITLE_UPDATED
        );
    }

    #[test]
    fn an_ordinary_event_is_not_a_snapshot() {
        // expect: an ordinary event is no snapshot
        assert!(!SampleEvent::Deleted.is_snapshot());
    }

    #[test]
    fn a_recorded_stream_marks_its_snapshots_in_the_metadata() {
        // when: a creation and a snapshot are recorded
        let stream = recorded(
            &a_sample(),
            vec![
                SampleEvent::Created {
                    title: "The Loom".to_owned(),
                    description: "A silent machine.".to_owned(),
                    kind: SampleKind::Ordinary,
                },
                SampleEvent::Snapshotted {
                    title: "The Loom".to_owned(),
                    description: "A silent machine.".to_owned(),
                    deleted: false,
                    shelf: None,
                },
            ],
        );

        // then: only the snapshot is marked one
        assert!(!stream[0].metadata.is_snapshot);
        assert!(stream[1].metadata.is_snapshot);
    }
}
