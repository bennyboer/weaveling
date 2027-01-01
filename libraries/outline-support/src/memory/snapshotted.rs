use eventsourcing::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryKnownOutlines, Rows};

#[derive(Serialize, Deserialize)]
struct Written {
    project: String,
    sections: String,
    version: u64,
}

/// Every outline known, its sections as the tables keep them, at the version they were told at.
impl Snapshotted for InMemoryKnownOutlines {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|(project, (sections, version))| Written {
                project: project.clone(),
                sections: crate::kept::to_column(sections),
                version: version.count(),
            })
            .collect();
        written.sort_by(|one, other| one.project.cmp(&other.project));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut rows = Rows::with_capacity(written.len());
        for each in written {
            let sections = crate::kept::read(&each.sections).map_err(|unreadable| Unreadable {
                why: unreadable.to_string(),
            })?;
            rows.insert(each.project, (sections, Version::of(each.version)));
        }
        *self.write() = rows;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use tombstones::InMemoryTombstones;
    use transactions::{InMemoryTransactions, Transactions};

    use crate::{InMemoryKnownOutlines, KnownOutlines, OutlinedSection};

    use super::*;

    #[tokio::test]
    async fn the_outlines_put_back_are_those_held() {
        // given: an outline kept in memory
        let outlines = InMemoryKnownOutlines::new(InMemoryTombstones::new());
        let transactions = InMemoryTransactions::new();
        let sections = vec![OutlinedSection {
            section: "section_market".to_owned(),
            depth: 0,
            title: Some("The market".to_owned()),
            scenes: vec!["scene_stalls".to_owned()],
        }];
        let mut transaction = transactions
            .begin()
            .await
            .expect("beginning should succeed");
        outlines
            .remember(&mut transaction, "project_loom", &sections, Version::of(3))
            .await
            .expect("remembering should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        // when: what it holds is put back into an empty one
        let put_back = InMemoryKnownOutlines::new(InMemoryTombstones::new());
        put_back
            .put_back(outlines.held())
            .expect("what was held should put back");

        // then: it holds the same sections at the same version
        assert_eq!(
            put_back
                .sections_of(None, "project_loom")
                .await
                .expect("reading should succeed"),
            Some(sections)
        );
        assert_eq!(put_back.held(), outlines.held());
    }
}
