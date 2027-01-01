use eventsourcing::Codec;
use ids::OffsetDateTime;
use outline_core::{
    Attachment, IdeaLink, OutlineEvent, PlacedSection, ProjectLink, RemovedSection, SceneLink,
    SectionId, SectionTitle,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
enum StoredOutlineEvent {
    Started {
        project: String,
    },
    SectionAdded {
        section: String,
        under: Option<String>,
        after: Option<String>,
        title: String,
    },
    SectionRetitled {
        section: String,
        title: String,
    },
    SectionMoved {
        section: String,
        under: Option<String>,
        after: Option<String>,
    },
    SectionPromoted {
        section: String,
    },
    SectionDemoted {
        section: String,
    },
    SectionRemoved {
        section: String,
    },
    Attached {
        attachment: StoredAttachment,
        to: String,
        after: Option<StoredAttachment>,
    },
    Detached {
        attachment: StoredAttachment,
        from: String,
    },
    RemovedForgotten {
        sections: Vec<String>,
    },
    Discarded,
    Snapshotted {
        project: String,
        sections: Vec<StoredPlacedSection>,
        removed: Vec<StoredRemovedSection>,
        discarded: bool,
    },
}

#[derive(Serialize, Deserialize)]
struct StoredRemovedSection {
    section: String,
    under: Option<String>,
    after: Option<String>,
    title: String,
    children: Vec<String>,
    attachments: Vec<StoredAttachment>,
    removed_at: i128,
}

#[derive(Serialize, Deserialize)]
struct StoredPlacedSection {
    section: String,
    parent: Option<String>,
    title: String,
    attachments: Vec<StoredAttachment>,
}

#[derive(Serialize, Deserialize)]
enum StoredAttachment {
    Scene(String),
    Idea(String),
}

impl From<&Attachment> for StoredAttachment {
    fn from(attachment: &Attachment) -> Self {
        match attachment {
            Attachment::Scene(scene) => Self::Scene(scene.as_str().to_owned()),
            Attachment::Idea(idea) => Self::Idea(idea.as_str().to_owned()),
        }
    }
}

impl From<StoredAttachment> for Attachment {
    fn from(stored: StoredAttachment) -> Self {
        match stored {
            StoredAttachment::Scene(scene) => Self::Scene(SceneLink::from(scene)),
            StoredAttachment::Idea(idea) => Self::Idea(IdeaLink::from(idea)),
        }
    }
}

#[derive(Debug)]
pub enum Unreadable {
    Section(ids::InvalidId),
    Title(outline_core::InvalidSectionTitle),
    Time(i128),
}

pub fn codec() -> Codec<OutlineEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredOutlineEvent::from(event))
                .expect("a stored outline event is plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredOutlineEvent>(body)
                .ok()
                .and_then(|stored| OutlineEvent::try_from(stored).ok())
        },
    }
}

fn to_text(section: &SectionId) -> String {
    section.to_string()
}

fn to_section(text: &str) -> Result<SectionId, Unreadable> {
    text.parse().map_err(Unreadable::Section)
}

fn maybe_section(text: Option<String>) -> Result<Option<SectionId>, Unreadable> {
    text.as_deref().map(to_section).transpose()
}

fn to_title(text: &str) -> Result<SectionTitle, Unreadable> {
    SectionTitle::new(text).map_err(Unreadable::Title)
}

impl From<&PlacedSection> for StoredPlacedSection {
    fn from(placed: &PlacedSection) -> Self {
        Self {
            section: to_text(&placed.section),
            parent: placed.parent.as_ref().map(to_text),
            title: placed.title.as_str().to_owned(),
            attachments: placed
                .attachments
                .iter()
                .map(StoredAttachment::from)
                .collect(),
        }
    }
}

impl TryFrom<StoredPlacedSection> for PlacedSection {
    type Error = Unreadable;

    fn try_from(stored: StoredPlacedSection) -> Result<Self, Self::Error> {
        Ok(Self {
            section: to_section(&stored.section)?,
            parent: maybe_section(stored.parent)?,
            title: to_title(&stored.title)?,
            attachments: stored
                .attachments
                .into_iter()
                .map(Attachment::from)
                .collect(),
        })
    }
}

impl From<&RemovedSection> for StoredRemovedSection {
    fn from(removed: &RemovedSection) -> Self {
        Self {
            section: to_text(&removed.section),
            under: removed.under.as_ref().map(to_text),
            after: removed.after.as_ref().map(to_text),
            title: removed.title.as_str().to_owned(),
            children: removed.children.iter().map(to_text).collect(),
            attachments: removed
                .attachments
                .iter()
                .map(StoredAttachment::from)
                .collect(),
            removed_at: removed.removed_at.unix_timestamp_nanos(),
        }
    }
}

impl TryFrom<StoredRemovedSection> for RemovedSection {
    type Error = Unreadable;

    fn try_from(stored: StoredRemovedSection) -> Result<Self, Self::Error> {
        Ok(Self {
            section: to_section(&stored.section)?,
            under: maybe_section(stored.under)?,
            after: maybe_section(stored.after)?,
            title: to_title(&stored.title)?,
            children: stored
                .children
                .iter()
                .map(|child| to_section(child))
                .collect::<Result<_, _>>()?,
            attachments: stored
                .attachments
                .into_iter()
                .map(Attachment::from)
                .collect(),
            removed_at: OffsetDateTime::from_unix_timestamp_nanos(stored.removed_at)
                .map_err(|_| Unreadable::Time(stored.removed_at))?,
        })
    }
}

impl From<&OutlineEvent> for StoredOutlineEvent {
    fn from(event: &OutlineEvent) -> Self {
        match event {
            OutlineEvent::Started { project } => Self::Started {
                project: project.as_str().to_owned(),
            },
            OutlineEvent::SectionAdded {
                section,
                under,
                after,
                title,
            } => Self::SectionAdded {
                section: to_text(section),
                under: under.as_ref().map(to_text),
                after: after.as_ref().map(to_text),
                title: title.as_str().to_owned(),
            },
            OutlineEvent::SectionRetitled { section, title } => Self::SectionRetitled {
                section: to_text(section),
                title: title.as_str().to_owned(),
            },
            OutlineEvent::SectionMoved {
                section,
                under,
                after,
            } => Self::SectionMoved {
                section: to_text(section),
                under: under.as_ref().map(to_text),
                after: after.as_ref().map(to_text),
            },
            OutlineEvent::SectionPromoted { section } => Self::SectionPromoted {
                section: to_text(section),
            },
            OutlineEvent::SectionDemoted { section } => Self::SectionDemoted {
                section: to_text(section),
            },
            OutlineEvent::SectionRemoved { section } => Self::SectionRemoved {
                section: to_text(section),
            },
            OutlineEvent::Attached {
                attachment,
                to,
                after,
            } => Self::Attached {
                attachment: StoredAttachment::from(attachment),
                to: to_text(to),
                after: after.as_ref().map(StoredAttachment::from),
            },
            OutlineEvent::Detached { attachment, from } => Self::Detached {
                attachment: StoredAttachment::from(attachment),
                from: to_text(from),
            },
            OutlineEvent::RemovedForgotten { sections } => Self::RemovedForgotten {
                sections: sections.iter().map(to_text).collect(),
            },
            OutlineEvent::Discarded => Self::Discarded,
            OutlineEvent::Snapshotted {
                project,
                sections,
                removed,
                discarded,
            } => Self::Snapshotted {
                project: project.as_str().to_owned(),
                sections: sections.iter().map(StoredPlacedSection::from).collect(),
                removed: removed.iter().map(StoredRemovedSection::from).collect(),
                discarded: *discarded,
            },
        }
    }
}

impl TryFrom<StoredOutlineEvent> for OutlineEvent {
    type Error = Unreadable;

    fn try_from(stored: StoredOutlineEvent) -> Result<Self, Self::Error> {
        Ok(match stored {
            StoredOutlineEvent::Started { project } => Self::Started {
                project: ProjectLink::from(project),
            },
            StoredOutlineEvent::SectionAdded {
                section: which,
                under,
                after,
                title,
            } => Self::SectionAdded {
                section: to_section(&which)?,
                under: maybe_section(under)?,
                after: maybe_section(after)?,
                title: to_title(&title)?,
            },
            StoredOutlineEvent::SectionRetitled {
                section: which,
                title,
            } => Self::SectionRetitled {
                section: to_section(&which)?,
                title: to_title(&title)?,
            },
            StoredOutlineEvent::SectionMoved {
                section: which,
                under,
                after,
            } => Self::SectionMoved {
                section: to_section(&which)?,
                under: maybe_section(under)?,
                after: maybe_section(after)?,
            },
            StoredOutlineEvent::SectionPromoted { section: which } => Self::SectionPromoted {
                section: to_section(&which)?,
            },
            StoredOutlineEvent::SectionDemoted { section: which } => Self::SectionDemoted {
                section: to_section(&which)?,
            },
            StoredOutlineEvent::SectionRemoved { section: which } => Self::SectionRemoved {
                section: to_section(&which)?,
            },
            StoredOutlineEvent::Attached {
                attachment,
                to,
                after,
            } => Self::Attached {
                attachment: Attachment::from(attachment),
                to: to_section(&to)?,
                after: after.map(Attachment::from),
            },
            StoredOutlineEvent::Detached { attachment, from } => Self::Detached {
                attachment: Attachment::from(attachment),
                from: to_section(&from)?,
            },
            StoredOutlineEvent::RemovedForgotten { sections } => Self::RemovedForgotten {
                sections: sections
                    .iter()
                    .map(|section| to_section(section))
                    .collect::<Result<_, _>>()?,
            },
            StoredOutlineEvent::Discarded => Self::Discarded,
            StoredOutlineEvent::Snapshotted {
                project,
                sections,
                removed,
                discarded,
            } => Self::Snapshotted {
                project: ProjectLink::from(project),
                sections: sections
                    .into_iter()
                    .map(PlacedSection::try_from)
                    .collect::<Result<Vec<_>, _>>()?,
                removed: removed
                    .into_iter()
                    .map(RemovedSection::try_from)
                    .collect::<Result<Vec<_>, _>>()?,
                discarded,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(event: OutlineEvent) -> OutlineEvent {
        let codec = codec();

        (codec.event)((codec.body)(&event)).expect("what we just wrote should be readable")
    }

    fn a_section(seconds: i64) -> SectionId {
        SectionId::generate(OffsetDateTime::UNIX_EPOCH + ids::Duration::seconds(seconds))
    }

    fn a_title(saying: &str) -> SectionTitle {
        SectionTitle::new(saying).expect("the title should be usable")
    }

    #[test]
    fn every_event_survives_the_journey_through_the_column() {
        // given: a part and a chapter
        let part = a_section(1_000);
        let chapter = a_section(2_000);

        // then: every kind of event comes back from storage as it went in
        for event in [
            OutlineEvent::Started {
                project: ProjectLink::from("project_1"),
            },
            OutlineEvent::SectionAdded {
                section: chapter,
                under: Some(part),
                after: None,
                title: a_title("Chapter One"),
            },
            OutlineEvent::SectionAdded {
                section: part,
                under: None,
                after: Some(chapter),
                title: a_title("Part One"),
            },
            OutlineEvent::SectionRetitled {
                section: chapter,
                title: a_title("Chapter Two"),
            },
            OutlineEvent::SectionMoved {
                section: chapter,
                under: Some(part),
                after: Some(part),
            },
            OutlineEvent::SectionPromoted { section: chapter },
            OutlineEvent::SectionDemoted { section: chapter },
            OutlineEvent::SectionRemoved { section: chapter },
            OutlineEvent::Attached {
                attachment: Attachment::scene("scene_1"),
                to: chapter,
                after: Some(Attachment::scene("scene_2")),
            },
            OutlineEvent::Attached {
                attachment: Attachment::idea("idea_1"),
                to: chapter,
                after: Some(Attachment::scene("scene_1")),
            },
            OutlineEvent::Attached {
                attachment: Attachment::scene("scene_1"),
                to: chapter,
                after: None,
            },
            OutlineEvent::Detached {
                attachment: Attachment::scene("scene_1"),
                from: chapter,
            },
            OutlineEvent::Detached {
                attachment: Attachment::idea("idea_1"),
                from: chapter,
            },
            OutlineEvent::RemovedForgotten {
                sections: vec![part, chapter],
            },
            OutlineEvent::Snapshotted {
                project: ProjectLink::from("project_1"),
                sections: vec![
                    PlacedSection {
                        section: part,
                        parent: None,
                        title: a_title("Part One"),
                        attachments: Vec::new(),
                    },
                    PlacedSection {
                        section: chapter,
                        parent: Some(part),
                        title: a_title("Chapter One"),
                        attachments: vec![
                            Attachment::scene("scene_1"),
                            Attachment::idea("idea_1"),
                            Attachment::scene("scene_2"),
                        ],
                    },
                ],
                removed: vec![RemovedSection {
                    section: a_section(3_000),
                    under: Some(part),
                    after: Some(chapter),
                    title: a_title("Chapter Two"),
                    children: vec![a_section(4_000)],
                    attachments: vec![Attachment::scene("scene_3")],
                    removed_at: OffsetDateTime::UNIX_EPOCH + ids::Duration::nanoseconds(5_000_001),
                }],
                discarded: false,
            },
        ] {
            assert_eq!(round_trip(event.clone()), event);
        }
    }

    #[test]
    fn a_snapshot_keeps_the_reading_order_of_its_sections_and_their_scenes() {
        // given: a snapshot of sections, each with scenes out of order
        let shape = OutlineEvent::Snapshotted {
            project: ProjectLink::from("project_1"),
            sections: (1..=4)
                .map(|nth| PlacedSection {
                    section: a_section(nth * 1_000),
                    parent: None,
                    title: a_title(&format!("Section {nth}")),
                    attachments: vec![
                        Attachment::scene(&format!("scene_{nth}b")),
                        Attachment::scene(&format!("scene_{nth}a")),
                    ],
                })
                .collect(),
            removed: Vec::new(),
            discarded: false,
        };

        // then: it comes back from storage as it went in
        assert_eq!(
            round_trip(shape.clone()),
            shape,
            "the outline is the work's order, so nothing about it may be reordered in a column"
        );
    }

    #[test]
    fn a_body_written_in_a_shape_we_no_longer_know_reads_as_nothing() {
        // given: a body in a shape no event has
        let nonsense = serde_json::json!({ "WrittenByAHandFromAnotherAge": { "runes": 3 } });

        // then: it reads as no event
        assert!(((codec().event)(nonsense)).is_none());
    }

    #[test]
    fn a_stored_section_that_is_not_an_id_reads_as_nothing() {
        // given: a stored event naming a section by something that is not an id
        let bent = serde_json::json!({ "SectionPromoted": { "section": "not_a_section" } });

        // then: it reads as no event
        assert!(
            ((codec().event)(bent)).is_none(),
            "an id the domain cannot parse must not become an event"
        );
    }

    #[test]
    fn an_untitled_section_round_trips_because_the_domain_allows_one() {
        // given: an untitled section added
        let bare = OutlineEvent::SectionAdded {
            section: a_section(1_000),
            under: None,
            after: None,
            title: a_title(""),
        };

        // then: it comes back from storage as it went in
        assert_eq!(
            round_trip(bare.clone()),
            bare,
            "a section is added untitled and named afterwards, so blank has to survive storage"
        );
    }

    #[test]
    fn a_stored_title_the_domain_would_refuse_reads_as_nothing() {
        // given: a stored retitling to a title the domain refuses
        let controlled = serde_json::json!({
            "SectionRetitled": { "section": a_section(1_000).to_string(), "title": "a\u{7}b" }
        });

        // then: it reads as no event
        assert!(
            ((codec().event)(controlled)).is_none(),
            "a row the domain would refuse must not become an event, or an aggregate could \
             replay into a state its own rules forbid"
        );
    }
}
