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

#[derive(Serialize, Deserialize)]
struct WrittenCounts {
    words: Vec<Written>,
    trashing: Value,
}

/// The word count of every scene with its project and the version it was counted at.
/// Whether each scene lies in the trash, with the version that was told at.
/// The tombstones of deleted scenes are written by the feature's tombstones.
impl Snapshotted for InMemoryWordCountCatalog {
    fn held(&self) -> Value {
        let counts = self.read();
        let words: Vec<Written> = counts
            .words
            .iter()
            .map(|(scene, kept)| Written {
                scene: scene.as_str().to_owned(),
                project: kept.project.as_str().to_owned(),
                words: kept.words,
                version: kept.version,
            })
            .collect();

        snapshots::written(&WrittenCounts {
            words,
            trashing: self.trash.held(),
        })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: WrittenCounts = snapshots::read(held)?;
        let words = written
            .words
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
        self.trash.put_back(written.trashing)?;
        *self.write() = Counts { words };

        Ok(())
    }
}
