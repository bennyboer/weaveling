use eventsourcing::Version;
use ideas_core::{IdeaId, IdeaSummary, IdeaTitle, ProjectLink};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryIdeaCatalog, Listed};

#[derive(Serialize, Deserialize)]
struct Written {
    id: String,
    version: u64,
    project: String,
    title: String,
    in_the_trash: bool,
}

/// Every idea listed, with its version, its project, its title and whether it is in the trash.
impl Snapshotted for InMemoryIdeaCatalog {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .values()
            .map(|summary| Written {
                id: summary.id.to_string(),
                version: summary.version.count(),
                project: summary.project.as_str().to_owned(),
                title: summary.title.as_str().to_owned(),
                in_the_trash: summary.in_the_trash,
            })
            .collect();
        written.sort_by(|one, other| one.id.cmp(&other.id));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut listed = Listed::new();
        for each in written {
            let id: IdeaId = each.id.parse().map_err(|invalid| Unreadable {
                why: format!("{} is no idea id: {invalid}", each.id),
            })?;
            let title = IdeaTitle::new(&each.title).map_err(|invalid| Unreadable {
                why: format!("the title of {id} is unfit: {invalid}"),
            })?;
            listed.insert(
                id,
                IdeaSummary {
                    id,
                    version: Version::of(each.version),
                    project: ProjectLink::from(each.project),
                    title,
                    in_the_trash: each.in_the_trash,
                },
            );
        }
        *self.write() = listed;

        Ok(())
    }
}
