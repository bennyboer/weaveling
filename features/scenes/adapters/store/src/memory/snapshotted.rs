use scenes_core::{IdeaLink, ProjectLink, SceneId, SceneTitle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Bytes, Snapshotted, Unreadable};

use super::{InMemorySceneStore, Scenes, StoredScene};

#[derive(Serialize, Deserialize)]
struct Written {
    scene: String,
    project: String,
    title: String,
    ideas: Vec<String>,
    version: u64,
    prose_version: u64,
    state: Bytes,
    untold: bool,
    trashed_until: Option<i64>,
}

/// Every scene with its project, title, linked ideas, versions, whole text, whether it is told,
/// and until when it stays in the trash if it lies there.
impl Snapshotted for InMemorySceneStore {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|(id, stored)| Written {
                scene: id.to_string(),
                project: stored.project.as_str().to_owned(),
                title: stored.title.as_str().to_owned(),
                ideas: stored
                    .ideas
                    .iter()
                    .map(|idea| idea.as_str().to_owned())
                    .collect(),
                version: stored.version,
                prose_version: stored.prose_version,
                state: Bytes(stored.state.clone()),
                untold: stored.untold,
                trashed_until: stored.trashed_until.map(clock::in_microseconds),
            })
            .collect();
        written.sort_by(|one, other| one.scene.cmp(&other.scene));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut scenes = Scenes::new();
        for each in written {
            let id: SceneId = each.scene.parse().map_err(|_| Unreadable {
                why: format!("{} is no scene id", each.scene),
            })?;
            let title = SceneTitle::new(&each.title).map_err(|unfit| Unreadable {
                why: format!("the title of {} is unfit: {unfit}", each.scene),
            })?;
            let trashed_until = each
                .trashed_until
                .map(|kept| {
                    clock::from_microseconds(kept).ok_or_else(|| Unreadable {
                        why: format!("{} stays in the trash until no moment there is", each.scene),
                    })
                })
                .transpose()?;
            scenes.insert(
                id,
                StoredScene {
                    project: ProjectLink::from(each.project),
                    title,
                    ideas: each.ideas.into_iter().map(IdeaLink::from).collect(),
                    version: each.version,
                    prose_version: each.prose_version,
                    state: each.state.0,
                    untold: each.untold,
                    trashed_until,
                },
            );
        }
        *self.write() = scenes;

        Ok(())
    }
}
