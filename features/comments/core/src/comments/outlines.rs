use outline_support::{OutlinedSection, ToldSection};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::comments::{Asked, CommentsCore, Places};
use crate::error::CommentsError;
use crate::link::{SceneLink, SectionLink};

impl CommentsCore {
    /// Keeps a work's sections as the outline told them at a version.
    /// The sections come in reading order, each after its parent.
    pub async fn remember_outline(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        sections: &[ToldSection],
        version: u64,
    ) -> Result<(), CommentsError> {
        let outlined = outline_support::nested(sections);

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.outlines
                .remember(
                    transaction,
                    project,
                    &outlined,
                    eventsourcing::Version::of(version),
                )
                .await?;

            Ok(())
        })
    }

    /// Forgets the outline of a work, discarded at a time, so a late outline does not bring its sections back.
    pub async fn forget_outline(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.outlines.forget(transaction, project, at).await?;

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
            Some(project) => self
                .outlines
                .sections_of(None, project)
                .await?
                .unwrap_or_default(),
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
        .skip_while(|outlined| outlined.section != section.as_str());
    let Some(top) = outlined.next() else {
        return (Vec::new(), Vec::new());
    };
    let mut scenes: Vec<SceneLink> = top
        .scenes
        .iter()
        .map(|scene| SceneLink::from(scene.as_str()))
        .collect();
    let mut sections = vec![SectionLink::from(top.section.as_str())];
    for under in outlined.take_while(|outlined| outlined.depth > top.depth) {
        sections.push(SectionLink::from(under.section.as_str()));
        scenes.extend(
            under
                .scenes
                .iter()
                .map(|scene| SceneLink::from(scene.as_str())),
        );
    }

    (scenes, sections)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(section: &str, parent: Option<&str>) -> ToldSection {
        ToldSection {
            section: section.to_owned(),
            parent: parent.map(str::to_owned),
            title: None,
            scenes: vec![format!("scene_in_{section}")],
        }
    }

    #[test]
    fn within_a_section_lie_the_sections_under_it_and_all_their_scenes_and_nothing_after_it() {
        // given: a book, a chapter in it, a group in that, and a second book
        let outline = outline_support::nested(&[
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
}
