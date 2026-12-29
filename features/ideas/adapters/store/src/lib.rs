use eventsourcing::Codec;
use ideas_core::{IdeaEvent, IdeaTitle, ProjectLink};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

#[derive(Serialize, Deserialize)]
enum StoredIdeaEvent {
    Captured {
        project: String,
        title: String,
    },
    Retitled {
        title: String,
    },
    Trashed {
        title: String,
        #[serde(with = "time::serde::rfc3339")]
        until: OffsetDateTime,
    },
    Restored,
    Discarded,
    Snapshotted {
        project: String,
        title: String,
        discarded: bool,
        #[serde(with = "time::serde::rfc3339::option")]
        trashed_until: Option<OffsetDateTime>,
    },
}

pub fn codec() -> Codec<IdeaEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredIdeaEvent::from(event))
                .expect("a stored idea event is plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredIdeaEvent>(body)
                .ok()
                .and_then(|stored| IdeaEvent::try_from(stored).ok())
        },
    }
}

impl From<&IdeaEvent> for StoredIdeaEvent {
    fn from(event: &IdeaEvent) -> Self {
        match event {
            IdeaEvent::Captured { project, title } => Self::Captured {
                project: project.as_str().to_owned(),
                title: title.as_str().to_owned(),
            },
            IdeaEvent::Retitled(title) => Self::Retitled {
                title: title.as_str().to_owned(),
            },
            IdeaEvent::Trashed { title, until } => Self::Trashed {
                title: title.as_str().to_owned(),
                until: *until,
            },
            IdeaEvent::Restored => Self::Restored,
            IdeaEvent::Discarded => Self::Discarded,
            IdeaEvent::Snapshotted {
                project,
                title,
                discarded,
                trashed_until,
            } => Self::Snapshotted {
                project: project.as_str().to_owned(),
                title: title.as_str().to_owned(),
                discarded: *discarded,
                trashed_until: *trashed_until,
            },
        }
    }
}

impl TryFrom<StoredIdeaEvent> for IdeaEvent {
    type Error = ideas_core::InvalidIdeaTitle;

    fn try_from(stored: StoredIdeaEvent) -> Result<Self, Self::Error> {
        Ok(match stored {
            StoredIdeaEvent::Captured { project, title } => Self::Captured {
                project: ProjectLink::from(project),
                title: IdeaTitle::new(&title)?,
            },
            StoredIdeaEvent::Retitled { title } => Self::Retitled(IdeaTitle::new(&title)?),
            StoredIdeaEvent::Trashed { title, until } => Self::Trashed {
                title: IdeaTitle::new(&title)?,
                until,
            },
            StoredIdeaEvent::Restored => Self::Restored,
            StoredIdeaEvent::Discarded => Self::Discarded,
            StoredIdeaEvent::Snapshotted {
                project,
                title,
                discarded,
                trashed_until,
            } => Self::Snapshotted {
                project: ProjectLink::from(project),
                title: IdeaTitle::new(&title)?,
                discarded,
                trashed_until,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(event: IdeaEvent) -> IdeaEvent {
        let codec = codec();

        (codec.event)((codec.body)(&event)).expect("what we just wrote should be readable")
    }

    fn a_title(saying: &str) -> IdeaTitle {
        IdeaTitle::new(saying).expect("the title should be usable")
    }

    #[test]
    fn every_event_survives_the_journey_through_the_column() {
        // expect: every kind of event reads back as it was written
        for event in [
            IdeaEvent::Captured {
                project: ProjectLink::from("project_1"),
                title: a_title("A girl in a wood"),
            },
            IdeaEvent::Retitled(a_title("The fox who lied")),
            IdeaEvent::Trashed {
                title: a_title("The fox who lied"),
                until: clock::at(3_000),
            },
            IdeaEvent::Restored,
            IdeaEvent::Discarded,
            IdeaEvent::Snapshotted {
                project: ProjectLink::from("project_1"),
                title: a_title("A crown of straw"),
                discarded: true,
                trashed_until: None,
            },
            IdeaEvent::Snapshotted {
                project: ProjectLink::from("project_1"),
                title: a_title("Unwritten"),
                discarded: false,
                trashed_until: Some(clock::at(3_000)),
            },
        ] {
            assert_eq!(round_trip(event.clone()), event);
        }
    }

    #[test]
    fn a_body_written_in_a_shape_we_no_longer_know_reads_as_nothing() {
        // given: a body in a shape no event has
        let nonsense = serde_json::json!({ "WrittenByAHandFromAnotherAge": { "runes": 3 } });

        // then: it reads as no event
        assert!(((codec().event)(nonsense)).is_none());
    }

    #[test]
    fn an_untitled_idea_round_trips_because_the_domain_allows_one() {
        // expect: an untitled retitling reads back as it was written
        assert_eq!(
            round_trip(IdeaEvent::Retitled(IdeaTitle::untitled())),
            IdeaEvent::Retitled(IdeaTitle::untitled())
        );
    }

    #[test]
    fn a_stored_title_the_domain_would_refuse_reads_as_nothing() {
        // given: a stored title holding a control character
        let controlled = serde_json::json!({ "Retitled": { "title": "a\u{7}b" } });

        // then: it reads as no event
        assert!(
            ((codec().event)(controlled)).is_none(),
            "a row the domain would refuse must not become an event, or an aggregate could \
             replay into a state its own rules forbid"
        );
    }

    #[test]
    fn the_stored_shape_names_its_variant() {
        // when: a snapshot is written
        let written = (codec().body)(&IdeaEvent::Snapshotted {
            project: ProjectLink::from("project_1"),
            title: a_title("A crown of straw"),
            discarded: true,
            trashed_until: None,
        });

        // then: its body is named for its variant
        assert_eq!(
            written,
            serde_json::json!({
                "Snapshotted": {
                    "project": "project_1",
                    "title": "A crown of straw",
                    "discarded": true,
                    "trashed_until": null,
                }
            })
        );
    }
}
