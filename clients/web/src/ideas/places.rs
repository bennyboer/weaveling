use crate::appearances::model::Place;
use crate::outline::model::{Section, SectionId};
use crate::scenes::model::{SceneId, SceneSummary};

/// Whether any of the places is a section or a scene not known yet.
pub fn any_unknown(places: &[Place], sections: &[Section], scenes: &[SceneSummary]) -> bool {
    places.iter().any(|place| match place {
        Place::Section(id) => sections.iter().all(|section| &section.section != id),
        Place::Scene(id) => scenes.iter().all(|scene| &scene.id != id),
    })
}

/// The sections among the places, each with its title; one untitled or not known is called `untitled`.
pub fn sections_named(
    places: &[Place],
    sections: &[Section],
    untitled: impl Fn() -> String,
) -> Vec<(SectionId, String)> {
    places
        .iter()
        .filter_map(|place| match place {
            Place::Section(id) => Some(id.clone()),
            Place::Scene(_) => None,
        })
        .map(|id| {
            let named = sections
                .iter()
                .find(|section| section.section == id)
                .map(|section| section.title.clone())
                .filter(|title| !title.is_empty())
                .unwrap_or_else(&untitled);

            (id, named)
        })
        .collect()
}

/// The scenes among the places, each as it is shown; one not known is called `untitled`.
pub fn scenes_named(
    places: &[Place],
    scenes: &[SceneSummary],
    untitled: impl Fn() -> String,
) -> Vec<(SceneId, String)> {
    places
        .iter()
        .filter_map(|place| match place {
            Place::Scene(id) => Some(id.clone()),
            Place::Section(_) => None,
        })
        .map(|id| {
            let named = scenes
                .iter()
                .find(|scene| scene.id == id)
                .map(SceneSummary::shown_as)
                .unwrap_or_else(&untitled);

            (id, named)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_section(id: &str, title: &str) -> Section {
        Section {
            section: SectionId::from(id.to_owned()),
            parent: None,
            title: title.to_owned(),
            attachments: Vec::new(),
        }
    }

    fn a_scene(id: &str, title: &str) -> SceneSummary {
        SceneSummary {
            id: SceneId::from(id.to_owned()),
            title: title.to_owned(),
            opening: String::new(),
        }
    }

    fn in_section(id: &str) -> Place {
        Place::Section(SectionId::from(id.to_owned()))
    }

    fn in_scene(id: &str) -> Place {
        Place::Scene(SceneId::from(id.to_owned()))
    }

    fn untitled() -> String {
        "untitled".to_owned()
    }

    #[test]
    fn a_place_not_known_yet_is_told_apart() {
        // given: one section and one scene known
        let sections = [a_section("section_1", "Warp")];
        let scenes = [a_scene("scene_1", "Weft")];

        // expect: places among them are all known
        assert!(!crate::ideas::places::any_unknown(
            &[in_section("section_1"), in_scene("scene_1")],
            &sections,
            &scenes
        ));
        // and: a section or a scene not among them is not
        assert!(crate::ideas::places::any_unknown(
            &[in_section("section_2")],
            &sections,
            &scenes
        ));
        assert!(crate::ideas::places::any_unknown(
            &[in_scene("scene_2")],
            &sections,
            &scenes
        ));
    }

    #[test]
    fn the_sections_noted_in_are_named_by_their_titles() {
        // given: places in two sections and a scene, one section untitled
        let places = [
            in_section("section_1"),
            in_scene("scene_1"),
            in_section("section_2"),
            in_section("section_3"),
        ];
        let sections = [a_section("section_1", "Warp"), a_section("section_2", "")];

        // when: the sections are named
        let named = crate::ideas::places::sections_named(&places, &sections, untitled);

        // then: each section is there in order, one untitled or not known called untitled
        assert_eq!(
            named,
            vec![
                (SectionId::from("section_1".to_owned()), "Warp".to_owned()),
                (SectionId::from("section_2".to_owned()), untitled()),
                (SectionId::from("section_3".to_owned()), untitled()),
            ]
        );
    }

    #[test]
    fn the_scenes_linked_to_are_named_as_they_are_shown() {
        // given: places in two scenes and a section, one scene not known
        let places = [
            in_scene("scene_1"),
            in_section("section_1"),
            in_scene("scene_2"),
        ];
        let scenes = [a_scene("scene_1", "Weft")];

        // when: the scenes are named
        let named = crate::ideas::places::scenes_named(&places, &scenes, untitled);

        // then: each scene is there in order, one not known called untitled
        assert_eq!(
            named,
            vec![
                (SceneId::from("scene_1".to_owned()), "Weft".to_owned()),
                (SceneId::from("scene_2".to_owned()), untitled()),
            ]
        );
    }
}
