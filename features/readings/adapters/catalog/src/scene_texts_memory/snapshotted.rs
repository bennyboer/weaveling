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

/// Every scene's text known, with the version it was kept at.
/// The tombstones of deleted scenes are written with the feature's tombstones.
impl Snapshotted for InMemoryKnownSceneTexts {
    fn held(&self) -> Value {
        let written: Vec<Written> = self
            .read()
            .iter()
            .map(|(scene, kept)| Written {
                scene: scene.to_string(),
                blocks: kept.blocks.iter().map(blocks::kept_as).collect(),
                version: kept.version,
            })
            .collect();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let texts: Texts = written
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
        *self.write() = texts;

        Ok(())
    }
}
