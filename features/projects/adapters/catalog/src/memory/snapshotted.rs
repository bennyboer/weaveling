use eventsourcing::Version;
use projects_core::{ProjectId, ProjectName, ProjectSummary};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryProjectCatalog, Listed};

#[derive(Serialize, Deserialize)]
struct Written {
    id: String,
    version: u64,
    name: String,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    trashed_until: Option<OffsetDateTime>,
}

/// Every project listed, with its version, its name, its times and until when it is in the trash.
impl Snapshotted for InMemoryProjectCatalog {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .values()
            .map(|summary| Written {
                id: summary.id.to_string(),
                version: summary.version.count(),
                name: summary.name.as_str().to_owned(),
                created_at: summary.created_at,
                updated_at: summary.updated_at,
                trashed_until: summary.trashed_until,
            })
            .collect();
        written.sort_by(|one, other| one.id.cmp(&other.id));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut listed = Listed::new();
        for each in written {
            let id: ProjectId = each.id.parse().map_err(|invalid| Unreadable {
                why: format!("{} is no project id: {invalid}", each.id),
            })?;
            let name = ProjectName::new(&each.name).map_err(|invalid| Unreadable {
                why: format!("the name of {id} is unfit: {invalid}"),
            })?;
            listed.insert(
                id,
                ProjectSummary {
                    id,
                    version: Version::of(each.version),
                    name,
                    created_at: each.created_at,
                    updated_at: each.updated_at,
                    trashed_until: each.trashed_until,
                },
            );
        }
        *self.write() = listed;

        Ok(())
    }
}
