use crate::link::{ProjectLink, SceneLink};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordCount {
    pub scene: SceneLink,
    pub words: u64,
}

/// A scene's count as it is told to whoever follows its project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountToTell {
    pub project: ProjectLink,
    pub words: u64,
}
