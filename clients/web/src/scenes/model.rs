use scenes_contract::SceneSummaryDTO;

use crate::ideas::model::IdeaId;
use crate::speech;

crate::shared::ids::id! {
    /// Names a scene.
    SceneId
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    pub id: SceneId,
    pub title: String,
    pub ideas: Vec<IdeaId>,
    pub text: String,
    pub version: u64,
}

impl Scene {
    pub fn summarized(&self) -> SceneSummary {
        SceneSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            opening: words::opening_of(&self.text),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneSummary {
    pub id: SceneId,
    pub title: String,
    pub opening: String,
}

impl SceneSummary {
    pub fn shown_as(&self) -> String {
        if !self.title.trim().is_empty() {
            return self.title.clone();
        }

        match self.opening.as_str() {
            "" => speech::say("scene-empty"),
            opening => opening.to_owned(),
        }
    }
}

pub fn hold(held: &mut Vec<SceneSummary>, summary: SceneSummary) {
    match held.iter_mut().find(|known| known.id == summary.id) {
        Some(known) => *known = summary,
        None => held.push(summary),
    }
}

pub fn let_go(held: &mut Vec<SceneSummary>, gone: &SceneId) {
    held.retain(|known| &known.id != gone);
}

pub fn to_scene_summary(dto: SceneSummaryDTO) -> SceneSummary {
    SceneSummary {
        id: SceneId::from(dto.id),
        title: dto.title,
        opening: dto.opening,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_summary(id: &str, title: &str) -> SceneSummary {
        SceneSummary {
            id: SceneId::from(id.to_owned()),
            title: title.to_owned(),
            opening: String::new(),
        }
    }

    #[test]
    fn a_scene_not_held_is_added() {
        // given: a scene held
        let mut held = vec![a_summary("scene_1", "The arrival")];

        // when: another is held
        hold(&mut held, a_summary("scene_2", "The loom"));

        // then: both are held, the new one last
        assert_eq!(
            held,
            vec![
                a_summary("scene_1", "The arrival"),
                a_summary("scene_2", "The loom")
            ]
        );
    }

    #[test]
    fn a_scene_held_already_is_replaced_and_not_held_twice() {
        // given: a scene held
        let mut held = vec![a_summary("scene_1", "The arrival")];

        // when: it is held again, retitled
        hold(&mut held, a_summary("scene_1", "The departure"));

        // then: only the retitled one is held
        assert_eq!(held, vec![a_summary("scene_1", "The departure")]);
    }

    #[test]
    fn a_scene_gone_is_let_go_and_the_others_stay() {
        // given: two scenes held
        let mut held = vec![
            a_summary("scene_1", "The arrival"),
            a_summary("scene_2", "The loom"),
        ];

        // when: the first is let go
        let_go(&mut held, &SceneId::from("scene_1".to_owned()));

        // then: only the other is held
        assert_eq!(held, vec![a_summary("scene_2", "The loom")]);
    }
}
