use comments_core::{OutlinedSection, SceneLink, SectionLink};
use serde::{Deserialize, Serialize};

/// A section of an outline as the stores write it, in memory's snapshots and in the tables alike.
#[derive(Serialize, Deserialize)]
pub(crate) struct WrittenSection {
    section: String,
    depth: u8,
    scenes: Vec<String>,
}

/// The sections as they are written.
pub(crate) fn written(sections: &[OutlinedSection]) -> Vec<WrittenSection> {
    sections
        .iter()
        .map(|outlined| WrittenSection {
            section: outlined.section.as_str().to_owned(),
            depth: outlined.depth,
            scenes: outlined
                .scenes
                .iter()
                .map(|scene| scene.as_str().to_owned())
                .collect(),
        })
        .collect()
}

/// The sections read back from how they were written.
pub(crate) fn read(written: Vec<WrittenSection>) -> Vec<OutlinedSection> {
    written
        .into_iter()
        .map(|each| OutlinedSection {
            section: SectionLink::from(each.section),
            depth: each.depth,
            scenes: each.scenes.into_iter().map(SceneLink::from).collect(),
        })
        .collect()
}
