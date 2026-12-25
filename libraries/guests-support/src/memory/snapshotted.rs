use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryGuestAccess, Kept};
use crate::Subject;

#[derive(Serialize, Deserialize)]
struct Written {
    words: Vec<WrittenWord>,
    forgotten: Vec<WrittenForgotten>,
}

#[derive(Serialize, Deserialize)]
struct WrittenWord {
    subject_kind: String,
    subject_id: String,
    guest_kind: String,
    guest_id: String,
    version: u64,
    let_in: bool,
}

#[derive(Serialize, Deserialize)]
struct WrittenForgotten {
    subject_kind: String,
    subject_id: String,
    guest_kind: String,
    guest_id: String,
    #[serde(with = "time::serde::rfc3339")]
    forgotten_at: OffsetDateTime,
}

/// Every word on who is let in where, at the version of the guest that told it, and every guest forgotten on a
/// subject, with when.
impl Snapshotted for InMemoryGuestAccess {
    fn held(&self) -> Value {
        let kept = self.kept();
        let words = kept
            .words
            .iter()
            .map(
                |((subject, guest_kind, guest_id), (version, let_in))| WrittenWord {
                    subject_kind: subject.kind.clone(),
                    subject_id: subject.id.clone(),
                    guest_kind: (*guest_kind).to_owned(),
                    guest_id: guest_id.clone(),
                    version: *version,
                    let_in: *let_in,
                },
            )
            .collect();
        let mut forgotten: Vec<WrittenForgotten> = kept
            .forgotten
            .iter()
            .map(
                |((subject, guest_kind, guest_id), forgotten_at)| WrittenForgotten {
                    subject_kind: subject.kind.clone(),
                    subject_id: subject.id.clone(),
                    guest_kind: (*guest_kind).to_owned(),
                    guest_id: guest_id.clone(),
                    forgotten_at: *forgotten_at,
                },
            )
            .collect();
        forgotten.sort_by(|one, other| {
            (
                &one.subject_kind,
                &one.subject_id,
                &one.guest_kind,
                &one.guest_id,
            )
                .cmp(&(
                    &other.subject_kind,
                    &other.subject_id,
                    &other.guest_kind,
                    &other.guest_id,
                ))
        });

        snapshots::written(&Written { words, forgotten })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let mut kept = Kept::default();
        for word in written.words {
            kept.words.insert(
                (
                    Subject::new(&word.subject_kind, &word.subject_id),
                    guest_kind(&word.guest_kind)?,
                    word.guest_id,
                ),
                (word.version, word.let_in),
            );
        }
        for each in written.forgotten {
            kept.forgotten.insert(
                (
                    Subject::new(&each.subject_kind, &each.subject_id),
                    guest_kind(&each.guest_kind)?,
                    each.guest_id,
                ),
                each.forgotten_at,
            );
        }
        *self.kept() = kept;

        Ok(())
    }
}

/// The kind of guest a written kind names, `guest` or `account`.
fn guest_kind(written: &str) -> Result<&'static str, Unreadable> {
    match written {
        "guest" => Ok("guest"),
        "account" => Ok("account"),
        other => Err(Unreadable {
            why: format!("{other} is not a kind of guest"),
        }),
    }
}
