use readings_core::SceneLink;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryKnownSceneTexts, Kept, Texts};
use crate::kept::blocks::{self, KeptBlock};

#[derive(Serialize, Deserialize)]
struct Written {
    scene: String,
    blocks: Vec<KeptBlock>,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenTexts {
    texts: Vec<Written>,
    trashing: Value,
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

        snapshots::written(&WrittenTexts {
            texts,
            trashing: self.trash.held(),
        })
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
        self.trash.put_back(written.trashing)?;
        *self.write() = Texts { blocks };

        Ok(())
    }
}
