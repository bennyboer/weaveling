use readings_core::SceneLink;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryKnownSceneTexts, Kept, Texts, Trashing};
use crate::kept::blocks::{self, KeptBlock};

#[derive(Serialize, Deserialize)]
struct Written {
    scene: String,
    blocks: Vec<KeptBlock>,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenTrashing {
    scene: String,
    in_the_trash: bool,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenTexts {
    texts: Vec<Written>,
    trashing: Vec<WrittenTrashing>,
}

/// Every scene's text known, with the version it was kept at.
/// Whether each scene lies in the trash, with the version that was told at.
/// The tombstones of deleted scenes are written with the feature's tombstones.
impl Snapshotted for InMemoryKnownSceneTexts {
    fn held(&self) -> Value {
        let held = self.read();
        let texts: Vec<Written> = held
            .blocks
            .iter()
            .map(|(scene, kept)| Written {
                scene: scene.to_string(),
                blocks: kept.blocks.iter().map(blocks::kept_as).collect(),
                version: kept.version,
            })
            .collect();
        let trashing: Vec<WrittenTrashing> = held
            .trashing
            .iter()
            .map(|(scene, trashing)| WrittenTrashing {
                scene: scene.to_string(),
                in_the_trash: trashing.in_the_trash,
                version: trashing.version,
            })
            .collect();

        snapshots::written(&WrittenTexts { texts, trashing })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: WrittenTexts = snapshots::read(held)?;
        let blocks = written
            .texts
            .into_iter()
            .map(|each| {
                (
                    SceneLink::from(each.scene),
                    Kept {
                        blocks: each.blocks.into_iter().map(blocks::block_of).collect(),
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
        *self.write() = Texts { blocks, trashing };

        Ok(())
    }
}
