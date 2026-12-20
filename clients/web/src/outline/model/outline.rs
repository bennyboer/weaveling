use outline_contract::AttachmentDTO;
use outline_tree::{PlacedSection, Tree};

use crate::ideas::model::IdeaId;
use crate::scenes::model::SceneId;

crate::shared::ids::id! {
    /// Names the outline of a book.
    OutlineId
}

crate::shared::ids::id! {
    /// Names a section of an outline.
    SectionId
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attachment {
    Scene(SceneId),
    Idea(IdeaId),
}

pub fn to_attachment(dto: AttachmentDTO) -> Attachment {
    match dto {
        AttachmentDTO::Scene { id } => Attachment::Scene(SceneId::from(id)),
        AttachmentDTO::Idea { id } => Attachment::Idea(IdeaId::from(id)),
    }
}

/// A section as it stands in the outline: where it hangs, its title and what is attached to it.
pub type Section = PlacedSection<SectionId, String, Attachment>;

/// The sections of an outline as the tree that holds the rules for changing them,
/// the same rules the server keeps its outline by. Every question about where a section stands
/// is asked of it.
pub type Sections = Tree<SectionId, String, Attachment>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outline {
    pub id: OutlineId,
    pub version: u64,
    pub sections: Sections,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionChange {
    pub id: SectionId,
    pub parent: Option<SectionId>,
    pub title: String,
    pub attachments: Option<Vec<Attachment>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineChange {
    pub id: OutlineId,
    pub since: u64,
    pub version: u64,
    pub sections: Vec<SectionChange>,
}

impl Outline {
    pub fn fits(&self, change: &OutlineChange) -> bool {
        change.since == self.version
            || change
                .sections
                .iter()
                .all(|section| section.attachments.is_some())
    }

    pub fn changed_by(&self, change: OutlineChange) -> Self {
        let placed = change.sections.into_iter().map(|changed| Section {
            attachments: changed
                .attachments
                .unwrap_or_else(|| self.sections.attachments_in(&changed.id).to_vec()),
            section: changed.id,
            parent: changed.parent,
            title: changed.title,
        });

        Self {
            id: change.id,
            version: change.version,
            sections: Sections::of(placed),
        }
    }

    pub fn holds(&self, attachment: &Attachment) -> bool {
        self.sections.section_holding(attachment).is_some()
    }

    pub fn scenes_of(&self, section: &SectionId) -> Vec<SceneId> {
        crate::outline::model::scenes_in(self.sections.attachments_in(section))
    }

    pub fn ideas_of(&self, section: &SectionId) -> Vec<IdeaId> {
        crate::outline::model::ideas_in(self.sections.attachments_in(section))
    }

    /// The sibling right before a section.
    pub fn before(&self, section: &SectionId) -> Option<SectionId> {
        let rank = self.sections.rank_of(section)?;

        rank.checked_sub(1)
            .and_then(|back| self.sections.siblings_of(section).get(back).cloned())
    }

    pub fn can_promote(&self, section: &SectionId) -> bool {
        self.sections.parent_of(section).is_some()
    }

    pub fn can_demote(&self, section: &SectionId) -> bool {
        self.sections.rank_of(section).is_some_and(|rank| rank > 0)
    }

    pub fn can_move_earlier(&self, section: &SectionId) -> bool {
        self.can_demote(section)
    }

    pub fn can_move_later(&self, section: &SectionId) -> bool {
        self.sections
            .rank_of(section)
            .is_some_and(|rank| rank + 1 < self.sections.siblings_of(section).len())
    }

    /// The sibling a section lands after when moved one step, later or earlier.
    pub fn landing_for(&self, section: &SectionId, later: bool) -> Option<SectionId> {
        let siblings = self.sections.siblings_of(section);
        let rank = self.sections.rank_of(section)?;

        match later {
            true => siblings.get(rank + 1).cloned(),
            false => rank
                .checked_sub(2)
                .and_then(|before| siblings.get(before).cloned()),
        }
    }
}

/// The scenes among what is attached to a section, in their order.
pub fn scenes_in(attachments: &[Attachment]) -> Vec<SceneId> {
    attachments
        .iter()
        .filter_map(|attachment| match attachment {
            Attachment::Scene(scene) => Some(scene.clone()),
            Attachment::Idea(_) => None,
        })
        .collect()
}

/// The ideas among what is attached to a section, in their order.
pub fn ideas_in(attachments: &[Attachment]) -> Vec<IdeaId> {
    attachments
        .iter()
        .filter_map(|attachment| match attachment {
            Attachment::Idea(idea) => Some(idea.clone()),
            Attachment::Scene(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_section(id: &str, parent: Option<&str>) -> Section {
        Section {
            section: SectionId::from(id.to_owned()),
            parent: parent.map(|parent| SectionId::from(parent.to_owned())),
            title: id.to_owned(),
            attachments: Vec::new(),
        }
    }

    fn an_outline(sections: Vec<Section>) -> Outline {
        Outline {
            id: OutlineId::from("outline_1".to_owned()),
            version: 1,
            sections: Sections::of(sections),
        }
    }

    fn read(outline: &Outline) -> Vec<(usize, &str)> {
        outline
            .sections
            .reading_order()
            .into_iter()
            .filter_map(|(depth, section)| {
                outline
                    .sections
                    .title_of(section)
                    .map(|title| (depth, title.as_str()))
            })
            .collect()
    }

    fn a_scene(id: &str) -> Attachment {
        Attachment::Scene(SceneId::from(id.to_owned()))
    }

    fn changed(id: &str, attachments: Option<Vec<Attachment>>) -> SectionChange {
        SectionChange {
            id: SectionId::from(id.to_owned()),
            parent: None,
            title: id.to_owned(),
            attachments,
        }
    }

    fn a_change_since(since: u64, attachments: Option<Vec<Attachment>>) -> OutlineChange {
        OutlineChange {
            id: OutlineId::from("outline_1".to_owned()),
            since,
            version: since + 1,
            sections: vec![changed("kept", attachments)],
        }
    }

    #[test]
    fn a_change_leaving_attachments_out_fits_only_the_outline_it_was_decided_from() {
        // given: an outline held
        let held = an_outline(vec![a_section("kept", None)]);

        // then: a change leaving attachments out fits it when decided from it
        assert!(held.fits(&a_change_since(1, None)));
        // and: not when decided from a later one
        assert!(
            !held.fits(&a_change_since(2, None)),
            "decided over a change this copy has not seen, the attachments it leaves out may have changed"
        );
        // and: a change telling attachments fits it either way
        assert!(
            held.fits(&a_change_since(2, Some(Vec::new()))),
            "a change telling every section's attachments fits whatever was held"
        );
    }

    #[test]
    fn a_change_takes_the_scenes_it_sends_and_keeps_the_scenes_it_does_not() {
        // given: an outline of sections with scenes and one without
        let mut kept = a_section("kept", None);
        kept.attachments = vec![a_scene("scene_1")];
        let mut moved = a_section("moved", None);
        moved.attachments = vec![a_scene("scene_2")];
        let held = an_outline(vec![kept, moved, a_section("removed", None)]);

        // when: a change sends the scenes of one section, leaves another's out and the last one away
        let now = held.changed_by(OutlineChange {
            id: OutlineId::from("outline_1".to_owned()),
            since: 6,
            version: 7,
            sections: vec![
                changed("new", None),
                changed("moved", Some(vec![a_scene("scene_2"), a_scene("scene_3")])),
                changed("kept", None),
            ],
        });

        // then: the outline is at the change's version
        assert_eq!(now.version, 7);
        // and: it holds the change's sections with the scenes sent or kept
        assert_eq!(
            now.sections
                .placed()
                .into_iter()
                .map(|section| (section.title, section.attachments))
                .collect::<Vec<_>>(),
            vec![
                ("new".to_owned(), Vec::new()),
                (
                    "moved".to_owned(),
                    vec![a_scene("scene_2"), a_scene("scene_3")]
                ),
                ("kept".to_owned(), vec![a_scene("scene_1")]),
            ],
            "the order and the sections are the server's, the scenes of a section it did not send are ours"
        );
    }

    #[test]
    fn a_book_is_read_depth_first_with_each_section_before_its_children() {
        // given: an outline with children stored after the next part
        let outline = an_outline(vec![
            a_section("part_1", None),
            a_section("part_2", None),
            a_section("chapter_1", Some("part_1")),
            a_section("scene_a", Some("chapter_1")),
            a_section("chapter_2", Some("part_1")),
            a_section("chapter_3", Some("part_2")),
        ]);

        // then: it reads each section followed by its own, deeper by one
        assert_eq!(
            read(&outline),
            vec![
                (0, "part_1"),
                (1, "chapter_1"),
                (2, "scene_a"),
                (1, "chapter_2"),
                (0, "part_2"),
                (1, "chapter_3"),
            ],
            "the outline keeps sections flat, so a child stored after the next part is still read inside its own"
        );
    }

    #[test]
    fn an_empty_book_has_nothing_to_read() {
        // expect: an empty outline reads as nothing
        assert!(an_outline(Vec::new()).sections.reading_order().is_empty());
    }
}
