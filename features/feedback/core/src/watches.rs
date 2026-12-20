use std::convert::Infallible;

use eventsourcing::{Agent, Aggregate, AggregateType, Event, EventMetadata, EventName, Version};

use crate::about::Subject;

pub const WATCHES_KIND: AggregateType = AggregateType::of("feedback-watches");

const WATCHED: EventName = EventName::of("WATCHED");
const STOPPED_WATCHING: EventName = EventName::of("STOPPED_WATCHING");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchesCommand {
    Watch { subject: Subject },
    StopWatching { subject: Subject },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchesEvent {
    Watched { subject: Subject },
    StoppedWatching { subject: Subject },
    Snapshotted { watched: Vec<Subject> },
}

/// What an account watches, so it is told of feedback given on it: one for each account, named by the account's id.
/// Watching what it watches already, or stopping what it does not watch, changes nothing.
/// Personal data: none beyond what the account chose to watch.
/// Kept so whoever watches a subject is told of feedback given on it.
/// Cleaned up: forgotten completely as its account is deleted; a subject drops out of it as the subject goes,
/// and every subject of a project as the account leaves the project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Watches {
    watched: Vec<Subject>,
}

impl Watches {
    /// Whether the account watches the subject.
    pub fn watches(&self, subject: &Subject) -> bool {
        self.watched.contains(subject)
    }

    /// What the account watches, in the order it began.
    pub fn watched(&self) -> &[Subject] {
        &self.watched
    }
}

impl Event for WatchesEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Watched { .. } => WATCHED,
            Self::StoppedWatching { .. } => STOPPED_WATCHING,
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

impl Aggregate for Watches {
    type Command = WatchesCommand;
    type Event = WatchesEvent;
    type Error = Infallible;

    const KIND: AggregateType = WATCHES_KIND;

    fn begin(command: WatchesCommand, agent: &Agent) -> Result<Vec<WatchesEvent>, Infallible> {
        Self::default().decide(command, agent)
    }

    fn from_first(event: &WatchesEvent, metadata: &EventMetadata) -> Option<Self> {
        let mut watches = Self::default();
        watches.apply(event, metadata);

        Some(watches)
    }

    fn decide(
        &self,
        command: WatchesCommand,
        _agent: &Agent,
    ) -> Result<Vec<WatchesEvent>, Infallible> {
        match command {
            WatchesCommand::Watch { subject } => {
                if self.watches(&subject) {
                    return Ok(Vec::new());
                }

                Ok(vec![WatchesEvent::Watched { subject }])
            }
            WatchesCommand::StopWatching { subject } => {
                if !self.watches(&subject) {
                    return Ok(Vec::new());
                }

                Ok(vec![WatchesEvent::StoppedWatching { subject }])
            }
        }
    }

    fn apply(&mut self, event: &WatchesEvent, _metadata: &EventMetadata) {
        match event {
            WatchesEvent::Watched { subject } => self.watched.push(subject.clone()),
            WatchesEvent::StoppedWatching { subject } => {
                self.watched.retain(|watched| watched != subject)
            }
            WatchesEvent::Snapshotted { watched } => self.watched = watched.clone(),
        }
    }

    fn snapshot(&self) -> WatchesEvent {
        WatchesEvent::Snapshotted {
            watched: self.watched.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{AccountId, AggregateContext, AggregateId};

    use super::*;
    use crate::id::FeedbackId;
    use crate::link::ReadingCopyLink;

    fn ada() -> Agent {
        Agent::Account(AccountId::from("account_ada"))
    }

    fn at() -> EventMetadata {
        EventMetadata {
            aggregate: AggregateId::from("account_ada".to_owned()),
            kind: WATCHES_KIND,
            version: Version::of(1),
            occurred_at: clock::at(1_000),
            agent: ada(),
            context: AggregateContext::default(),
            is_snapshot: false,
        }
    }

    fn the_copy() -> Subject {
        Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"))
    }

    fn a_thread() -> Subject {
        Subject::Feedback(FeedbackId::generate(time::OffsetDateTime::UNIX_EPOCH))
    }

    fn after(events: &[WatchesEvent]) -> Watches {
        let mut watches = Watches::default();
        for event in events {
            watches.apply(event, &at());
        }

        watches
    }

    #[test]
    fn an_account_watches_a_subject_once_and_stops_once() {
        // given: ada watches nothing
        let watches = Watches::default();

        // when: she watches the copy
        let watched = watches
            .decide(
                WatchesCommand::Watch {
                    subject: the_copy(),
                },
                &ada(),
            )
            .expect("watching never fails");

        // then: she watches it
        assert_eq!(
            watched,
            vec![WatchesEvent::Watched {
                subject: the_copy()
            }]
        );
        let watches = after(&watched);
        assert!(watches.watches(&the_copy()));

        // when: she stops
        let stopped = watches
            .decide(
                WatchesCommand::StopWatching {
                    subject: the_copy(),
                },
                &ada(),
            )
            .expect("stopping never fails");

        // then: she watches it no more
        assert!(!after(&[watched, stopped].concat()).watches(&the_copy()));
    }

    #[test]
    fn watching_what_is_watched_or_stopping_what_is_not_changes_nothing() {
        // given: ada watches the copy, and no thread
        let watches = after(&[WatchesEvent::Watched {
            subject: the_copy(),
        }]);

        // expect: watching the copy again, or stopping a thread, decides nothing
        for command in [
            WatchesCommand::Watch {
                subject: the_copy(),
            },
            WatchesCommand::StopWatching {
                subject: a_thread(),
            },
        ] {
            assert_eq!(watches.decide(command, &ada()), Ok(Vec::new()));
        }
    }

    #[test]
    fn a_snapshot_holds_what_is_watched() {
        // given: ada watches the copy and a thread
        let thread = a_thread();
        let watches = after(&[
            WatchesEvent::Watched {
                subject: the_copy(),
            },
            WatchesEvent::Watched {
                subject: thread.clone(),
            },
        ]);

        // when: it is snapshotted and read back
        let read_back = after(&[watches.snapshot()]);

        // then: both are still watched
        assert!(read_back.watches(&the_copy()));
        assert!(read_back.watches(&thread));
    }
}
