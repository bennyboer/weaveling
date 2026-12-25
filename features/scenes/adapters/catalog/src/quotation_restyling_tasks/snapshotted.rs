use std::collections::HashMap;

use scenes_core::{ProjectLink, QuotationRestylingProgress};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryQuotationRestylingTasks, Task};

#[derive(Serialize, Deserialize)]
struct Written {
    project: String,
    change: u64,
    total: u64,
    done: u64,
    finished: bool,
    cursor: Option<String>,
}

/// The latest quotation restyling of every project, with how far it has come and where it goes on.
impl Snapshotted for InMemoryQuotationRestylingTasks {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .latest()
            .iter()
            .map(|(project, task)| Written {
                project: project.as_str().to_owned(),
                change: task.progress.change,
                total: task.progress.total,
                done: task.progress.done,
                finished: task.progress.finished,
                cursor: task.cursor.clone(),
            })
            .collect();
        written.sort_by(|one, other| one.project.cmp(&other.project));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let latest: HashMap<ProjectLink, Task> = written
            .into_iter()
            .map(|each| {
                (
                    ProjectLink::from(each.project),
                    Task {
                        progress: QuotationRestylingProgress {
                            change: each.change,
                            total: each.total,
                            done: each.done,
                            finished: each.finished,
                        },
                        cursor: each.cursor,
                    },
                )
            })
            .collect();
        *self.latest() = latest;

        Ok(())
    }
}
