use eventsourcing::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryKnownProjects, Row, Rows};

#[derive(Serialize, Deserialize)]
struct Written {
    project: String,
    name: Option<WrittenName>,
    trash: Option<WrittenTrash>,
}

#[derive(Serialize, Deserialize)]
struct WrittenName {
    name: String,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenTrash {
    in_the_trash: bool,
    version: u64,
}

/// Every project known, with its name and whether it is in the trash, each at the version it was learned at.
impl Snapshotted for InMemoryKnownProjects {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|(project, row)| Written {
                project: project.clone(),
                name: row.name.as_ref().map(|(name, version)| WrittenName {
                    name: name.clone(),
                    version: version.count(),
                }),
                trash: row.trash.map(|(in_the_trash, version)| WrittenTrash {
                    in_the_trash,
                    version: version.count(),
                }),
            })
            .collect();
        written.sort_by(|one, other| one.project.cmp(&other.project));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let rows: Rows = written
            .into_iter()
            .map(|each| {
                let row = Row {
                    name: each.name.map(|name| (name.name, Version::of(name.version))),
                    trash: each
                        .trash
                        .map(|trash| (trash.in_the_trash, Version::of(trash.version))),
                };

                (each.project, row)
            })
            .collect();
        *self.write() = rows;

        Ok(())
    }
}
