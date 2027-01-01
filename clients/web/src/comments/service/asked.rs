use comments_contract::{AskedDTO, COUNTED_AT_ONCE, CommentDTO, GiverDTO, PlaceDTO, SubjectDTO};

use crate::comments::model::Comment;
use crate::comments::service::{COMMENTS, SUBJECT};
use crate::outline::model::SectionId;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::scenes::model::SceneId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;

/// Which comments are asked for: in a project, in some reading copies, on some scenes and sections of their text,
/// within a section of the work. Each narrows what the others leave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    pub project: Option<ProjectId>,
    pub reading_copies: Vec<ReadingCopyId>,
    pub scenes: Vec<SceneId>,
    pub sections: Vec<SectionId>,
    /// Who gave it, as the comments named them when it listed them.
    pub given_by: Vec<String>,
    /// On the scenes and sections within this section of the work as it reads now, in a copy or not.
    pub within: Option<SectionId>,
}

impl Asked {
    /// Everything in a project.
    pub fn in_project(project: &ProjectId) -> Self {
        Self {
            project: Some(project.clone()),
            ..Self::default()
        }
    }

    /// Everything in one reading copy.
    pub fn in_reading_copy(copy: &ReadingCopyId) -> Self {
        Self {
            reading_copies: vec![copy.clone()],
            ..Self::default()
        }
    }

    /// The query it is asked with, as the contract names subjects and places.
    pub(super) fn query(&self) -> String {
        let within = self
            .within
            .as_ref()
            .map(|section| format!("&within={section}"))
            .unwrap_or_default();
        let asked = AskedDTO {
            project: self.project.as_ref().map(ToString::to_string),
            subjects: self
                .reading_copies
                .iter()
                .map(|copy| SubjectDTO::ReadingCopy(copy.to_string()))
                .collect(),
            places: self
                .sections
                .iter()
                .map(|section| PlaceDTO::Section(section.to_string()))
                .chain(
                    self.scenes
                        .iter()
                        .map(|scene| PlaceDTO::Scene(scene.to_string())),
                )
                .collect(),
            given_by: GiverDTO::listed(&self.given_by.join(",")).unwrap_or_default(),
        }
        .to_query();

        format!("{asked}{within}")
    }

    /// The questions it is asked in, none looking on more than the comments looks on at once:
    /// the scenes, the one list that grows long, are parted among them, the sections asked with the first alone.
    fn in_questions(&self) -> Vec<Self> {
        let room = COUNTED_AT_ONCE
            .saturating_sub(self.reading_copies.len() + self.sections.len())
            .max(1);
        if self.scenes.len() <= room {
            return vec![self.clone()];
        }

        self.scenes
            .chunks(room)
            .enumerate()
            .map(|(at, scenes)| Self {
                scenes: scenes.to_vec(),
                sections: if at == 0 {
                    self.sections.clone()
                } else {
                    Vec::new()
                },
                ..self.clone()
            })
            .collect()
    }
}

/// What the comments answers where asked, in as many questions as it looks on places at once.
pub(super) async fn listed(
    route: &str,
    asked: &Asked,
    only: &str,
) -> Result<Vec<Comment>, ApiError> {
    let mut found = Vec::new();
    for question in asked.in_questions() {
        let told: Vec<CommentDTO> = http::got(
            &format!("{COMMENTS}/{route}?{}{only}", question.query()),
            SUBJECT,
        )
        .await?;
        for piece in told {
            found.push(crate::comments::model::to_comment(piece)?);
        }
    }

    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scenes(count: usize) -> Vec<SceneId> {
        (0..count)
            .map(|at| SceneId::from(format!("scene_{at}")))
            .collect()
    }

    #[test]
    fn the_narrowings_are_asked_together_in_one_query() {
        // given: a project, a scene and a section asked for together
        let asked = Asked {
            scenes: scenes(1),
            sections: vec![SectionId::from("section_morning".to_owned())],
            ..Asked::in_project(&ProjectId::from("project_loom".to_owned()))
        };

        // expect: one query naming each of them
        assert_eq!(
            asked.query(),
            "project=project_loom&places=section:section_morning,scene:scene_0"
        );
    }

    #[test]
    fn the_section_asked_within_follows_the_rest() {
        // given: a project's comments asked for within a section
        let asked = Asked {
            within: Some(SectionId::from("section_morning".to_owned())),
            ..Asked::in_project(&ProjectId::from("project_loom".to_owned()))
        };

        // expect: the section named after the project
        assert_eq!(asked.query(), "project=project_loom&within=section_morning");
    }

    #[test]
    fn many_scenes_are_parted_among_questions_and_the_sections_asked_once() {
        // given: more scenes than are looked on at once, beside a copy and a section
        let asked = Asked {
            scenes: scenes(COUNTED_AT_ONCE + 10),
            sections: vec![SectionId::from("section_morning".to_owned())],
            ..Asked::in_reading_copy(&ReadingCopyId::from("copy_loom".to_owned()))
        };

        // when: it is parted into questions
        let questions = asked.in_questions();

        // then: none looks on more than at once, every scene is asked once, and the copy narrows each
        assert!(questions.iter().all(|question| {
            question.scenes.len() + question.sections.len() + question.reading_copies.len()
                <= COUNTED_AT_ONCE
        }));
        assert_eq!(
            questions
                .iter()
                .flat_map(|question| question.scenes.clone())
                .collect::<Vec<_>>(),
            asked.scenes
        );
        assert!(
            questions
                .iter()
                .all(|question| question.reading_copies == asked.reading_copies)
        );
        // and: the section is asked with the first question alone
        assert_eq!(
            questions
                .iter()
                .map(|question| question.sections.len())
                .collect::<Vec<_>>(),
            [1, 0]
        );
    }
}
