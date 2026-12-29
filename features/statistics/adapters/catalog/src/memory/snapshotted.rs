use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use statistics_core::{ProjectLink, SceneLink};

use super::{Counts, InMemoryWordCountCatalog, Kept, Trashing};

#[derive(Serialize, Deserialize)]
struct Written {
    scene: String,
    project: String,
    words: u64,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenTrashing {
    scene: String,
    in_the_trash: bool,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenCounts {
    words: Vec<Written>,
    trashing: Vec<WrittenTrashing>,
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
        let trashing: Vec<WrittenTrashing> = counts
            .trashing
            .iter()
            .map(|(scene, trashing)| WrittenTrashing {
                scene: scene.as_str().to_owned(),
                in_the_trash: trashing.in_the_trash,
                version: trashing.version,
            })
            .collect();

        snapshots::written(&WrittenCounts { words, trashing })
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
        let trashing = written
            .trashing
            .into_iter()
            .map(|each| {
                (
                    SceneLink::from(each.scene),
                    Trashing {
                        in_the_trash: each.in_the_trash,
                        version: each.version,
                    },
                )
            })
            .collect();
        *self.write() = Counts { words, trashing };

        Ok(())
    }
}
