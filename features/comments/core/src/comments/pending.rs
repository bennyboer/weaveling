use std::collections::BTreeMap;

use crate::link::{SceneLink, SectionLink};

/// How many comments given are not done yet on each scene, on it or a passage in it, and on each section itself, in every copy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pending {
    pub scenes: BTreeMap<SceneLink, usize>,
    pub sections: BTreeMap<SectionLink, usize>,
    /// All of it, on a whole copy too, which lies on no scene and no section.
    pub total: usize,
}
