use eventsourcing::AccountId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;
use trash_core::{Kind, ProjectLink, TrashedComment};

use super::{InMemoryTrashList, InTheTrash, Kept, Things};

#[derive(Serialize, Deserialize)]
struct Written {
    kind: String,
    id: String,
    project: String,
    version: u64,
    in_the_trash: Option<WrittenInTheTrash>,
}

#[derive(Serialize, Deserialize)]
struct WrittenInTheTrash {
    title: String,
    deleted_by: Option<String>,
    trashed_at: i64,
    until: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    comment: Option<WrittenComment>,
}

#[derive(Serialize, Deserialize)]
struct WrittenComment {
    reading_copy: Option<String>,
    reply: bool,
    replies: u32,
    private: bool,
}

fn moment(microseconds: i64, of: &str) -> Result<OffsetDateTime, Unreadable> {
    clock::from_microseconds(microseconds).ok_or_else(|| Unreadable {
        why: format!("a moment of {of} is out of range"),
    })
}

/// Every thing the trash list keeps, with its kind, project and version, and what it was while in the trash.
/// The tombstones of things deleted for good are written by the feature's tombstones.
impl Snapshotted for InMemoryTrashList {
    fn held(&self) -> Value {
        let written: Vec<Written> = self
            .read()
            .iter()
            .map(|((kind, id), kept)| Written {
                kind: kind.as_str().to_owned(),
                id: id.clone(),
                project: kept.project.as_str().to_owned(),
                version: kept.version,
                in_the_trash: kept.in_the_trash.as_ref().map(|held| WrittenInTheTrash {
                    title: held.title.clone(),
                    deleted_by: held.deleted_by.as_ref().map(ToString::to_string),
                    trashed_at: clock::in_microseconds(held.trashed_at),
                    until: clock::in_microseconds(held.until),
                    comment: held.comment.as_ref().map(|comment| WrittenComment {
                        reading_copy: comment.reading_copy.clone(),
                        reply: comment.reply,
                        replies: comment.replies,
                        private: comment.private,
                    }),
                }),
            })
            .collect();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut things = Things::new();
        for each in written {
            let kind = Kind::named(&each.kind).ok_or_else(|| Unreadable {
                why: format!("{} is no kind of thing in the trash", each.kind),
            })?;
            let in_the_trash = match each.in_the_trash {
                Some(held) => Some(InTheTrash {
                    title: held.title,
                    deleted_by: held.deleted_by.map(AccountId::from),
                    trashed_at: moment(held.trashed_at, &each.id)?,
                    until: moment(held.until, &each.id)?,
                    comment: held.comment.map(|comment| TrashedComment {
                        reading_copy: comment.reading_copy,
                        reply: comment.reply,
                        replies: comment.replies,
                        private: comment.private,
                    }),
                }),
                None => None,
            };
            things.insert(
                (kind, each.id),
                Kept {
                    project: ProjectLink::from(each.project),
                    version: each.version,
                    in_the_trash,
                },
            );
        }
        *self.write() = things;

        Ok(())
    }
}
