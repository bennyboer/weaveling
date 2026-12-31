use outline_core::{Attachment, OutlineId, OutlineSummary, ProjectLink};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{Attachments, InMemoryOutlineCatalog, Listed};

#[derive(Serialize, Deserialize)]
struct Written {
    outlines: Vec<WrittenOutline>,
    attachments: Vec<WrittenAttachments>,
    indexed: Vec<WrittenIndexed>,
    removals: Vec<WrittenRemovals>,
}

#[derive(Serialize, Deserialize)]
struct WrittenRemovals {
    outline: String,
    since: i64,
}

#[derive(Serialize, Deserialize)]
struct WrittenOutline {
    id: String,
    project: String,
}

#[derive(Serialize, Deserialize)]
struct WrittenAttachments {
    outline: String,
    attachments: Vec<WrittenAttachment>,
}

#[derive(Serialize, Deserialize)]
enum WrittenAttachment {
    Scene(String),
    Idea(String),
}

#[derive(Serialize, Deserialize)]
struct WrittenIndexed {
    outline: String,
    as_of: u64,
}

/// Every outline listed with its project, the scenes and ideas each outline holds in their order,
/// the version each outline's attachments were indexed at,
/// and since when each outline remembers a removed section.
impl Snapshotted for InMemoryOutlineCatalog {
    fn held(&self) -> Value {
        let mut outlines: Vec<WrittenOutline> = self
            .read()
            .values()
            .map(|summary| WrittenOutline {
                id: summary.id.to_string(),
                project: summary.project.as_str().to_owned(),
            })
            .collect();
        outlines.sort_by(|one, other| one.id.cmp(&other.id));
        let attached = self.read_attachments();
        let mut attachments: Vec<WrittenAttachments> = attached
            .by_outline
            .iter()
            .map(|(outline, attachments)| WrittenAttachments {
                outline: outline.to_string(),
                attachments: attachments.iter().map(WrittenAttachment::from).collect(),
            })
            .collect();
        attachments.sort_by(|one, other| one.outline.cmp(&other.outline));
        let mut indexed: Vec<WrittenIndexed> = attached
            .indexed_as_of
            .iter()
            .map(|(outline, as_of)| WrittenIndexed {
                outline: outline.to_string(),
                as_of: *as_of,
            })
            .collect();
        indexed.sort_by(|one, other| one.outline.cmp(&other.outline));
        let mut removals: Vec<WrittenRemovals> = attached
            .removed_since
            .iter()
            .map(|(outline, since)| WrittenRemovals {
                outline: outline.to_string(),
                since: clock::in_microseconds(*since),
            })
            .collect();
        removals.sort_by(|one, other| one.outline.cmp(&other.outline));

        snapshots::written(&Written {
            outlines,
            attachments,
            indexed,
            removals,
        })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let mut listed = Listed::new();
        for each in written.outlines {
            let id = outline_in(&each.id)?;
            listed.insert(
                id,
                OutlineSummary {
                    id,
                    project: ProjectLink::from(each.project),
                },
            );
        }
        let mut attached = Attachments::default();
        for each in written.attachments {
            let outline = outline_in(&each.outline)?;
            let attachments: Vec<Attachment> =
                each.attachments.into_iter().map(Attachment::from).collect();
            for attachment in &attachments {
                attached
                    .by_attachment
                    .entry(attachment.clone())
                    .or_default()
                    .insert(outline);
            }
            attached.by_outline.insert(outline, attachments);
        }
        for each in written.indexed {
            attached
                .indexed_as_of
                .insert(outline_in(&each.outline)?, each.as_of);
        }
        for each in written.removals {
            let since = clock::from_microseconds(each.since).ok_or_else(|| Unreadable {
                why: format!("{} is no time", each.since),
            })?;
            attached
                .removed_since
                .insert(outline_in(&each.outline)?, since);
        }
        let mut into_listed = self.write();
        let mut into_attached = self.write_attachments();
        *into_listed = listed;
        *into_attached = attached;

        Ok(())
    }
}

fn outline_in(raw: &str) -> Result<OutlineId, Unreadable> {
    raw.parse().map_err(|invalid| Unreadable {
        why: format!("{raw} is no outline id: {invalid}"),
    })
}

impl From<&Attachment> for WrittenAttachment {
    fn from(attachment: &Attachment) -> Self {
        match attachment {
            Attachment::Scene(scene) => Self::Scene(scene.as_str().to_owned()),
            Attachment::Idea(idea) => Self::Idea(idea.as_str().to_owned()),
        }
    }
}

impl From<WrittenAttachment> for Attachment {
    fn from(written: WrittenAttachment) -> Self {
        match written {
            WrittenAttachment::Scene(scene) => Self::scene(&scene),
            WrittenAttachment::Idea(idea) => Self::idea(&idea),
        }
    }
}
