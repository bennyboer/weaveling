use readings_core::ProjectLink;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryKnownWorks, Work, Works};

#[derive(Serialize, Deserialize)]
struct Held {
    works: Vec<Written>,
    outlines: Value,
}

#[derive(Serialize, Deserialize)]
struct Written {
    project: String,
    title: Option<AtVersion<String>>,
    language: Option<AtVersion<Option<String>>>,
}

#[derive(Serialize, Deserialize)]
struct AtVersion<T> {
    kept: T,
    version: u64,
}

/// Every work known: its title and its language, each with the version it was kept at, and the outlines beside them.
/// The tombstones of deleted works are written with the feature's tombstones.
impl Snapshotted for InMemoryKnownWorks {
    fn held(&self) -> Value {
        let works: Vec<Written> = self
            .read()
            .iter()
            .map(|(project, work)| Written {
                project: project.to_string(),
                title: work.title.as_ref().map(|(title, version)| AtVersion {
                    kept: title.clone(),
                    version: *version,
                }),
                language: work.language.as_ref().map(|(language, version)| AtVersion {
                    kept: language.clone(),
                    version: *version,
                }),
            })
            .collect();

        snapshots::written(&Held {
            works,
            outlines: self.outlines.held(),
        })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let held: Held = snapshots::read(held)?;
        let works: Works = held
            .works
            .into_iter()
            .map(|each| {
                (
                    ProjectLink::from(each.project),
                    Work {
                        title: each.title.map(|title| (title.kept, title.version)),
                        language: each
                            .language
                            .map(|language| (language.kept, language.version)),
                    },
                )
            })
            .collect();
        self.outlines.put_back(held.outlines)?;
        *self.write() = works;

        Ok(())
    }
}
