use readings_core::{OutlinedSection, SceneLink, SectionLink};

/// The sections as the outlines kept with `outline-support` take them, each with its title.
pub(crate) fn to_outlined(sections: &[OutlinedSection]) -> Vec<outline_support::OutlinedSection> {
    sections
        .iter()
        .map(|outlined| outline_support::OutlinedSection {
            section: outlined.section.to_string(),
            depth: outlined.depth,
            title: Some(outlined.title.clone()),
            scenes: outlined.scenes.iter().map(SceneLink::to_string).collect(),
        })
        .collect()
}

/// The sections the outlines kept with `outline-support` hold, read back.
pub(crate) fn from_outlined(kept: Vec<outline_support::OutlinedSection>) -> Vec<OutlinedSection> {
    kept.into_iter()
        .map(|kept| OutlinedSection {
            section: SectionLink::from(kept.section),
            depth: kept.depth,
            title: kept.title.unwrap_or_default(),
            scenes: kept.scenes.into_iter().map(SceneLink::from).collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_come_back_as_they_were_kept() {
        // given: a nested section with scenes, and one without
        let sections = vec![
            OutlinedSection {
                section: SectionLink::from("section_market"),
                depth: 1,
                title: "The market".to_owned(),
                scenes: vec![
                    SceneLink::from("scene_stalls"),
                    SceneLink::from("scene_fish"),
                ],
            },
            OutlinedSection {
                section: SectionLink::from("section_evening"),
                depth: 0,
                title: String::new(),
                scenes: vec![],
            },
        ];

        // when: they are handed to the outlines and read back
        let read = crate::kept::works::from_outlined(crate::kept::works::to_outlined(&sections));

        // then: they are as they were
        assert_eq!(read, sections);
    }
}
