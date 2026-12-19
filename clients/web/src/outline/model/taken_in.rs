use outline_contract::{AttachmentDTO, OutlineEventDTO};
use outline_tree::{PlacedSection, Tree};

use crate::ideas::model::IdeaId;
use crate::outline::model::{Attachment, Outline, Section, SectionId};
use crate::scenes::model::SceneId;

/// The sections of an outline as the tree that holds the rules for changing them,
/// the same rules the server keeps its outline by.
type SectionsTree = Tree<SectionId, String, Attachment>;

impl Outline {
    /// Takes in an event told of this outline.
    /// Returns the outline a version further, or nothing when the event does not fit it.
    pub fn taken_in(self, event: OutlineEventDTO) -> Option<Self> {
        let Self {
            id,
            version,
            sections,
        } = self;
        let mut tree = SectionsTree::of(sections.into_iter().map(PlacedSection::from));
        let fitted = match event {
            OutlineEventDTO::SectionAdded {
                section,
                under,
                after,
                title,
            } => tree.add(
                section.into(),
                under.map(Into::into),
                after.map(Into::into).as_ref(),
                title,
            ),
            OutlineEventDTO::SectionRetitled { section, title } => {
                tree.retitle(&section.into(), title)
            }
            OutlineEventDTO::SectionMoved {
                section,
                under,
                after,
            } => tree.move_to(
                &section.into(),
                under.map(Into::into),
                after.map(Into::into).as_ref(),
            ),
            OutlineEventDTO::SectionPromoted { section } => tree.promote(&section.into()),
            OutlineEventDTO::SectionDemoted { section } => tree.demote(&section.into()),
            OutlineEventDTO::SectionRemoved { section } => tree.remove(&section.into()),
            OutlineEventDTO::Attached {
                attachment,
                to,
                after,
            } => tree.attach(
                Attachment::from(attachment),
                &to.into(),
                after.map(Attachment::from).as_ref(),
            ),
            OutlineEventDTO::Detached { attachment, .. } => {
                tree.detach(&Attachment::from(attachment))
            }
            OutlineEventDTO::Started { .. } | OutlineEventDTO::Discarded => return None,
        };
        fitted.ok()?;

        Some(Self {
            id,
            version: version + 1,
            sections: tree.placed().into_iter().map(Section::from).collect(),
        })
    }
}

impl From<AttachmentDTO> for Attachment {
    fn from(dto: AttachmentDTO) -> Self {
        match dto {
            AttachmentDTO::Scene { id } => Self::Scene(SceneId::from(id)),
            AttachmentDTO::Idea { id } => Self::Idea(IdeaId::from(id)),
        }
    }
}

impl From<Section> for PlacedSection<SectionId, String, Attachment> {
    fn from(section: Section) -> Self {
        Self {
            section: section.id,
            parent: section.parent,
            title: section.title,
            attachments: section.attachments,
        }
    }
}

impl From<PlacedSection<SectionId, String, Attachment>> for Section {
    fn from(placed: PlacedSection<SectionId, String, Attachment>) -> Self {
        Self {
            id: placed.section,
            parent: placed.parent,
            title: placed.title,
            attachments: placed.attachments,
        }
    }
}
