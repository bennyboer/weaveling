use readings_core::{OutlinedSection, ProjectLink, SceneLink, SectionLink};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryKnownWorks, Work, Works};

#[derive(Serialize, Deserialize)]
struct Written {
    project: String,
    title: Option<AtVersion<String>>,
    language: Option<AtVersion<Option<String>>>,
    outline: Option<AtVersion<Vec<WrittenSection>>>,
}

#[derive(Serialize, Deserialize)]
struct AtVersion<T> {
    kept: T,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenSection {
    section: String,
    depth: u8,
    title: String,
    scenes: Vec<String>,
}

/// Every work known: its title, its language and its outline, each with the version it was kept at.
/// The tombstones of deleted works are written with the feature's tombstones.
impl Snapshotted for InMemoryKnownWorks {
    fn held(&self) -> Value {
        let written: Vec<Written> = self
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
                outline: work.outline.as_ref().map(|(sections, version)| AtVersion {
                    kept: sections.iter().map(written_section).collect(),
                    version: *version,
                }),
            })
            .collect();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let works: Works = written
            .into_iter()
            .map(|each| {
                (
                    ProjectLink::from(each.project),
                    Work {
                        title: each.title.map(|title| (title.kept, title.version)),
                        language: each
                            .language
                            .map(|language| (language.kept, language.version)),
                        outline: each.outline.map(|outline| {
                            (
                                outline.kept.into_iter().map(read_section).collect(),
                                outline.version,
                            )
                        }),
                    },
                )
            })
            .collect();
        *self.write() = works;

        Ok(())
    }
}

fn written_section(outlined: &OutlinedSection) -> WrittenSection {
    WrittenSection {
        section: outlined.section.to_string(),
        depth: outlined.depth,
        title: outlined.title.clone(),
        scenes: outlined.scenes.iter().map(SceneLink::to_string).collect(),
    }
}

fn read_section(written: WrittenSection) -> OutlinedSection {
    OutlinedSection {
        section: SectionLink::from(written.section),
        depth: written.depth,
        title: written.title,
        scenes: written.scenes.into_iter().map(SceneLink::from).collect(),
    }
}
