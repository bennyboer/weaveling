use std::collections::BTreeSet;

use eventsourcing::AccountId;
use time::OffsetDateTime;

use crate::{Block, IdeaLink, ProjectLink, SceneId, SceneTitle};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneChange {
    Created {
        scene: SceneId,
        project: ProjectLink,
    },
    Retitled {
        scene: SceneId,
        project: ProjectLink,
        title: SceneTitle,
        version: u64,
    },
    OpeningChanged {
        scene: SceneId,
        project: ProjectLink,
        opening: String,
        version: u64,
    },
    IdeaLinked {
        scene: SceneId,
        project: ProjectLink,
        idea: IdeaLink,
        version: u64,
    },
    IdeaUnlinked {
        scene: SceneId,
        project: ProjectLink,
        idea: IdeaLink,
        version: u64,
    },
    Deleted {
        scene: SceneId,
        project: ProjectLink,
    },
    /// The scene went into the trash until the time given, with the title it had.
    Trashed {
        scene: SceneId,
        project: ProjectLink,
        title: SceneTitle,
        until: OffsetDateTime,
        deleted_by: Option<AccountId>,
        version: u64,
    },
    Restored {
        scene: SceneId,
        project: ProjectLink,
        version: u64,
    },
    WordsCounted {
        scene: SceneId,
        project: ProjectLink,
        words: usize,
        version: u64,
    },
    AssetsChanged {
        scene: SceneId,
        project: ProjectLink,
        assets: BTreeSet<String>,
        version: u64,
    },
    TextSettled {
        scene: SceneId,
        project: ProjectLink,
        blocks: Vec<Block>,
        version: u64,
    },
}

impl SceneChange {
    pub fn scene(&self) -> SceneId {
        match self {
            Self::IdeaLinked { scene, .. }
            | Self::IdeaUnlinked { scene, .. }
            | Self::Deleted { scene, .. }
            | Self::Trashed { scene, .. }
            | Self::Restored { scene, .. }
            | Self::Created { scene, .. }
            | Self::Retitled { scene, .. }
            | Self::OpeningChanged { scene, .. }
            | Self::WordsCounted { scene, .. }
            | Self::AssetsChanged { scene, .. }
            | Self::TextSettled { scene, .. } => *scene,
        }
    }

    pub fn project(&self) -> &ProjectLink {
        match self {
            Self::IdeaLinked { project, .. }
            | Self::IdeaUnlinked { project, .. }
            | Self::Deleted { project, .. }
            | Self::Trashed { project, .. }
            | Self::Restored { project, .. }
            | Self::Created { project, .. }
            | Self::Retitled { project, .. }
            | Self::OpeningChanged { project, .. }
            | Self::WordsCounted { project, .. }
            | Self::AssetsChanged { project, .. }
            | Self::TextSettled { project, .. } => project,
        }
    }
}
