use std::str::FromStr;

use comments_core::{CommentId, ProjectLink, ReadingCopyLink, Subject, WatchesEvent};
use eventsourcing::Codec;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
enum StoredWatchesEvent {
    Watched { subject: StoredSubject },
    StoppedWatching { subject: StoredSubject },
    Snapshotted { watched: Vec<StoredSubject> },
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum StoredSubject {
    ReadingCopy(String),
    Comment(String),
    LiveWork(String),
}

/// How the event store keeps an account's watches.
pub fn watches_codec() -> Codec<WatchesEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredWatchesEvent::from(event))
                .expect("stored watches are plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredWatchesEvent>(body)
                .ok()
                .and_then(|stored| WatchesEvent::try_from(stored).ok())
        },
    }
}

/// A subject the store holds that no longer reads back as one.
pub(crate) struct Unreadable;

impl From<&Subject> for StoredSubject {
    fn from(subject: &Subject) -> Self {
        match subject {
            Subject::ReadingCopy(copy) => Self::ReadingCopy(copy.to_string()),
            Subject::Comment(piece) => Self::Comment(piece.to_string()),
            Subject::LiveWork(project) => Self::LiveWork(project.to_string()),
        }
    }
}

impl TryFrom<StoredSubject> for Subject {
    type Error = Unreadable;

    fn try_from(stored: StoredSubject) -> Result<Self, Unreadable> {
        Ok(match stored {
            StoredSubject::ReadingCopy(copy) => Self::ReadingCopy(ReadingCopyLink::from(copy)),
            StoredSubject::Comment(piece) => {
                Self::Comment(CommentId::from_str(&piece).map_err(|_| Unreadable)?)
            }
            StoredSubject::LiveWork(project) => Self::LiveWork(ProjectLink::from(project)),
        })
    }
}

impl From<&WatchesEvent> for StoredWatchesEvent {
    fn from(event: &WatchesEvent) -> Self {
        match event {
            WatchesEvent::Watched { subject } => Self::Watched {
                subject: StoredSubject::from(subject),
            },
            WatchesEvent::StoppedWatching { subject } => Self::StoppedWatching {
                subject: StoredSubject::from(subject),
            },
            WatchesEvent::Snapshotted { watched } => Self::Snapshotted {
                watched: watched.iter().map(StoredSubject::from).collect(),
            },
        }
    }
}

impl TryFrom<StoredWatchesEvent> for WatchesEvent {
    type Error = Unreadable;

    fn try_from(stored: StoredWatchesEvent) -> Result<Self, Unreadable> {
        Ok(match stored {
            StoredWatchesEvent::Watched { subject } => Self::Watched {
                subject: Subject::try_from(subject)?,
            },
            StoredWatchesEvent::StoppedWatching { subject } => Self::StoppedWatching {
                subject: Subject::try_from(subject)?,
            },
            StoredWatchesEvent::Snapshotted { watched } => Self::Snapshotted {
                watched: watched
                    .into_iter()
                    .map(Subject::try_from)
                    .collect::<Result<_, _>>()?,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_event_of_an_account_watches_reads_back_as_it_was_kept() {
        // given: an event of each kind, watching a copy and a thread
        let copy = Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"));
        let thread = Subject::Comment(CommentId::generate(time::OffsetDateTime::UNIX_EPOCH));
        let codec = watches_codec();

        for event in [
            WatchesEvent::Watched {
                subject: copy.clone(),
            },
            WatchesEvent::StoppedWatching {
                subject: thread.clone(),
            },
            WatchesEvent::Snapshotted {
                watched: vec![copy.clone(), thread.clone()],
            },
        ] {
            // when: it is kept and read back
            let read_back = (codec.event)((codec.body)(&event));

            // then: it is the event kept
            assert_eq!(read_back, Some(event));
        }
    }

    #[test]
    fn a_thread_kept_under_an_id_that_names_no_piece_does_not_read_back() {
        // given: a watch kept for a thread whose id names no piece
        let kept = serde_json::json!({ "Watched": { "subject": { "Comment": "not-a-piece" } } });

        // expect: it reads back as no event
        assert_eq!((watches_codec().event)(kept), None);
    }
}
