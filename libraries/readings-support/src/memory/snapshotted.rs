use eventsourcing::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryKnownReadingCopies, Row, Rows};

#[derive(Serialize, Deserialize)]
struct Written {
    reading_copy: String,
    project: String,
    name: Option<WrittenName>,
    opening: Option<WrittenOpening>,
}

#[derive(Serialize, Deserialize)]
struct WrittenName {
    name: String,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenOpening {
    #[serde(with = "time::serde::rfc3339::option")]
    open_until: Option<OffsetDateTime>,
    version: u64,
}

/// Every reading copy known, with its project, its name and until when it is open, each at the version it was
/// learned at.
impl Snapshotted for InMemoryKnownReadingCopies {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|(reading_copy, row)| Written {
                reading_copy: reading_copy.clone(),
                project: row.project.clone(),
                name: row.name.as_ref().map(|(name, version)| WrittenName {
                    name: name.clone(),
                    version: version.count(),
                }),
                opening: row.opening.map(|(open_until, version)| WrittenOpening {
                    open_until,
                    version: version.count(),
                }),
            })
            .collect();
        written.sort_by(|one, other| one.reading_copy.cmp(&other.reading_copy));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let rows: Rows = written
            .into_iter()
            .map(|each| {
                let row = Row {
                    project: each.project,
                    name: each.name.map(|name| (name.name, Version::of(name.version))),
                    opening: each
                        .opening
                        .map(|opening| (opening.open_until, Version::of(opening.version))),
                };

                (each.reading_copy, row)
            })
            .collect();
        *self.write() = rows;

        Ok(())
    }
}
