use std::collections::HashMap;

use transactions::Transaction;

use crate::catalog::OutlinedSection;
use crate::comments::{Asked, CommentsCore, Places};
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

impl CommentsCore {
    /// What is asked, the section asked within taken for the sections and scenes within it, as the project's outline
    /// reads now, narrowing the places named where some are. A section the outline does not hold, or one asked within
    /// no project, holds nothing.
    pub(crate) async fn within_taken_in(&self, asked: &Asked) -> Result<Asked, CommentsError> {
        let Some(section) = &asked.within else {
            return Ok(asked.clone());
        };
        let outline = match &asked.project {
            Some(project) => {
                self.outlines
                    .outline_of(&ProjectLink::from(project.as_str()))
                    .await?
            }
            None => Vec::new(),
        };
        let (scenes, sections) = crate::comments::outlines::held_within(&outline, section);
        let places = match &asked.places {
            None => Places::Text { scenes, sections },
            Some(Places::Text {
                scenes: named_scenes,
                sections: named_sections,
            }) => Places::Text {
                scenes: named_scenes
                    .iter()
                    .filter(|scene| scenes.contains(scene))
                    .cloned()
                    .collect(),
                sections: named_sections
                    .iter()
                    .filter(|named| sections.contains(named))
                    .cloned()
                    .collect(),
            },
        };

        Ok(Asked {
            places: Some(places),
            within: None,
            ..asked.clone()
        })
    }
}

/// The scenes and sections within a section of an outline: the section itself, the sections under it however deep,
/// and the scenes attached to any of them; none where the outline does not hold the section.
fn held_within(
    outline: &[OutlinedSection],
    section: &SectionLink,
) -> (Vec<SceneLink>, Vec<SectionLink>) {
    let mut outlined = outline
        .iter()
        .skip_while(|outlined| &outlined.section != section);
    let Some(top) = outlined.next() else {
        return (Vec::new(), Vec::new());
    };
    let mut scenes = top.scenes.clone();
    let mut sections = vec![top.section.clone()];
    for under in outlined.take_while(|outlined| outlined.depth > top.depth) {
        sections.push(under.section.clone());
        scenes.extend(under.scenes.iter().cloned());
    }

    (scenes, sections)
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
    fn within_a_section_lie_the_sections_under_it_and_all_their_scenes_and_nothing_after_it() {
        // given: a book, a chapter in it, a group in that, and a second book
        let outline = nested(&[
            told("book", None),
            told("chapter", Some("book")),
            told("group", Some("chapter")),
            told("second", None),
        ]);

        // when: what lies within the chapter is asked for, and within a section the outline does not hold
        let within_chapter = held_within(&outline, &SectionLink::from("chapter"));
        let within_nothing = held_within(&outline, &SectionLink::from("gone"));

        // then: the chapter and the group, with their scenes, and nothing of the books
        assert_eq!(
            within_chapter,
            (
                vec![
                    SceneLink::from("scene_in_chapter"),
                    SceneLink::from("scene_in_group")
                ],
                vec![SectionLink::from("chapter"), SectionLink::from("group")]
            )
        );
        // and: nothing within a section not there
        assert_eq!(within_nothing, (Vec::new(), Vec::new()));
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
