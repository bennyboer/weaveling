use std::collections::HashMap;

use readings_core::{Contents, Part, ProjectLink, ReadingCopyId, SceneLink, SectionLink};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::InMemoryReadingCopyContents;
use crate::kept::blocks::{self, KeptBlock};

#[derive(Serialize, Deserialize)]
struct Written {
    copy: String,
    project: String,
    title: String,
    language: Option<String>,
    parts: Vec<WrittenPart>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum WrittenPart {
    Section {
        section: String,
        depth: u8,
        title: String,
    },
    Scene {
        scene: String,
        blocks: Vec<KeptBlock>,
    },
}

/// What each reading copy holds: its project, title, language, and its sections and scenes with their text.
impl Snapshotted for InMemoryReadingCopyContents {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|(copy, contents)| Written {
                copy: copy.to_string(),
                project: contents.project.to_string(),
                title: contents.title.clone(),
                language: contents.language.clone(),
                parts: contents.parts.iter().map(written_part).collect(),
            })
            .collect();
        written.sort_by(|one, other| one.copy.cmp(&other.copy));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut contents = HashMap::new();
        for each in written {
            let copy = each
                .copy
                .parse::<ReadingCopyId>()
                .map_err(|invalid| Unreadable {
                    why: format!("{} is no reading copy: {invalid}", each.copy),
                })?;
            contents.insert(
                copy,
                Contents {
                    project: ProjectLink::from(each.project),
                    title: each.title,
                    language: each.language,
                    parts: each.parts.into_iter().map(read_part).collect(),
                },
            );
        }
        *self.write() = contents;

        Ok(())
    }
}

fn written_part(part: &Part) -> WrittenPart {
    match part {
        Part::Section {
            section,
            depth,
            title,
        } => WrittenPart::Section {
            section: section.to_string(),
            depth: *depth,
            title: title.clone(),
        },
        Part::Scene { scene, blocks } => WrittenPart::Scene {
            scene: scene.to_string(),
            blocks: blocks.iter().map(blocks::kept_as).collect(),
        },
    }
}

fn read_part(written: WrittenPart) -> Part {
    match written {
        WrittenPart::Section {
            section,
            depth,
            title,
        } => Part::Section {
            section: SectionLink::from(section),
            depth,
            title,
        },
        WrittenPart::Scene { scene, blocks } => Part::Scene {
            scene: SceneLink::from(scene),
            blocks: blocks.into_iter().map(blocks::block_of).collect(),
        },
    }
}
