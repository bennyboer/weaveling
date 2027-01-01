use std::collections::HashMap;

use transactions::Transaction;

use crate::catalog::OutlinedSection;
use crate::comments::CommentsCore;
use crate::error::CommentsError;
use crate::link::{ProjectLink, SceneLink, SectionLink};

/// A section as the outline tells it: under which section it sits, rather than how deep, and its scenes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToldSection {
    pub section: SectionLink,
    pub parent: Option<SectionLink>,
    pub scenes: Vec<SceneLink>,
}

impl CommentsCore {
    /// Keeps a work's sections as the outline told them at a version.
    /// The sections come in reading order, each after its parent. A discarded outline is told without any.
    pub async fn remember_outline(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        sections: &[ToldSection],
        version: u64,
    ) -> Result<(), CommentsError> {
        let outlined = crate::comments::outlines::nested(sections);

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.outlines
                .keep_outline(transaction, &ProjectLink::from(project), &outlined, version)
                .await?;

            Ok(())
        })
    }
}

/// Each section with how deep it is nested, counted from its parent's depth.
/// A section whose parent is not among those before it is taken for one at the top.
fn nested(sections: &[ToldSection]) -> Vec<OutlinedSection> {
    let mut depths: HashMap<&SectionLink, u8> = HashMap::with_capacity(sections.len());

    sections
        .iter()
        .map(|told| {
            let depth = told
                .parent
                .as_ref()
                .and_then(|parent| depths.get(parent))
                .map_or(0, |above| above.saturating_add(1));
            depths.insert(&told.section, depth);

            OutlinedSection {
                section: told.section.clone(),
                depth,
                scenes: told.scenes.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(section: &str, parent: Option<&str>) -> ToldSection {
        ToldSection {
            section: SectionLink::from(section),
            parent: parent.map(SectionLink::from),
            scenes: vec![SceneLink::from(format!("scene_in_{section}"))],
        }
    }

    #[test]
    fn each_section_lies_one_deeper_than_its_parent_and_one_without_a_parent_known_at_the_top() {
        // given: a book, a chapter in it, a scene group in that, and one whose parent is not told
        let sections = [
            told("book", None),
            told("chapter", Some("book")),
            told("group", Some("chapter")),
            told("stray", Some("nowhere")),
        ];

        // when: they are nested
        let outlined = nested(&sections);

        // then: each lies as deep as it is nested, with its scenes
        let depths: Vec<(&str, u8)> = outlined
            .iter()
            .map(|section| (section.section.as_str(), section.depth))
            .collect();
        assert_eq!(
            depths,
            [("book", 0), ("chapter", 1), ("group", 2), ("stray", 0)]
        );
        assert_eq!(outlined[1].scenes, [SceneLink::from("scene_in_chapter")]);
    }
}
