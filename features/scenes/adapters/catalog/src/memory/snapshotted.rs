use scenes_core::{ProjectLink, SceneId, SceneTitle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemorySceneCatalog, Kept, Scenes};

#[derive(Serialize, Deserialize)]
struct Written {
    scene: String,
    project: String,
    title: String,
    title_version: u64,
    opening: String,
    opening_version: Option<u64>,
    in_the_trash: bool,
    trash_version: u64,
}

/// Every scene catalogued with its project, title, opening and whether it lies in the trash, each with the version it was told at.
/// The tombstones of forgotten scenes are written by the feature's tombstones.
impl Snapshotted for InMemorySceneCatalog {
    fn held(&self) -> Value {
        let written: Vec<Written> = self
            .read()
            .kept
            .iter()
            .map(|(id, kept)| Written {
                scene: id.to_string(),
                project: kept.project.as_str().to_owned(),
                title: kept.title.as_str().to_owned(),
                title_version: kept.title_version,
                opening: kept.opening.clone(),
                opening_version: kept.opening_version,
                in_the_trash: kept.in_the_trash,
                trash_version: kept.trash_version,
            })
            .collect();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut scenes = Scenes::default();
        for each in written {
            let id: SceneId = each.scene.parse().map_err(|_| Unreadable {
                why: format!("{} is no scene id", each.scene),
            })?;
            let title = SceneTitle::new(&each.title).map_err(|unfit| Unreadable {
                why: format!("the title of {} is unfit: {unfit}", each.scene),
            })?;
            scenes.kept.insert(
                id,
                Kept {
                    project: ProjectLink::from(each.project),
                    title,
                    title_version: each.title_version,
                    opening: each.opening,
                    opening_version: each.opening_version,
                    in_the_trash: each.in_the_trash,
                    trash_version: each.trash_version,
                },
            );
        }
        *self.write() = scenes;

        Ok(())
    }
}
