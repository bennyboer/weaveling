use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use statistics_core::{ProjectLink, SceneLink};

use super::{Counts, InMemoryWordCountCatalog, Kept};

#[derive(Serialize, Deserialize)]
struct Written {
    scene: String,
    project: String,
    words: u64,
    version: u64,
}

/// The word count of every scene with its project and the version it was counted at.
/// The tombstones of deleted scenes are written by the feature's tombstones.
impl Snapshotted for InMemoryWordCountCatalog {
    fn held(&self) -> Value {
        let written: Vec<Written> = self
            .read()
            .iter()
            .map(|(scene, kept)| Written {
                scene: scene.as_str().to_owned(),
                project: kept.project.as_str().to_owned(),
                words: kept.words,
                version: kept.version,
            })
            .collect();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let counts: Counts = written
            .into_iter()
            .map(|each| {
                (
                    SceneLink::from(each.scene),
                    Kept {
                        project: ProjectLink::from(each.project),
                        words: each.words,
                        version: each.version,
                    },
                )
            })
            .collect();
        *self.write() = counts;

        Ok(())
    }
}
