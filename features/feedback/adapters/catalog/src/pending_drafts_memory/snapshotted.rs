use feedback_core::PendingDraft;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::InMemoryPendingDraftCatalog;
use crate::kept::feedback::{self, KeptAbout, KeptBlock};
use crate::written::{self, WrittenAgent, WrittenVisibility};

#[derive(Serialize, Deserialize)]
struct Written {
    id: String,
    about: KeptAbout,
    visibility: WrittenVisibility,
    comment: Vec<KeptBlock>,
    written_by: WrittenAgent,
    #[serde(with = "time::serde::rfc3339")]
    written_at: OffsetDateTime,
}

/// Every draft waiting on a reading copy not heard of yet, with what it is about, what it says,
/// and who wrote it when.
impl Snapshotted for InMemoryPendingDraftCatalog {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|draft| Written {
                id: draft.id.to_string(),
                about: feedback::kept_about(&draft.about),
                visibility: written::written_visibility(draft.visibility),
                comment: feedback::kept_comment(&draft.comment),
                written_by: written::written_agent(&draft.written_by),
                written_at: draft.written_at,
            })
            .collect();
        written.sort_by(|one, other| one.id.cmp(&other.id));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let drafts = written
            .into_iter()
            .map(|each| {
                Ok(PendingDraft {
                    id: written::read_feedback_id(&each.id)?,
                    about: feedback::about_of(each.about).map_err(written::unreadable)?,
                    visibility: written::read_visibility(each.visibility),
                    comment: feedback::comment_of(each.comment).map_err(written::unreadable)?,
                    written_by: written::read_agent(each.written_by),
                    written_at: each.written_at,
                })
            })
            .collect::<Result<Vec<_>, Unreadable>>()?;
        *self.write() = drafts;

        Ok(())
    }
}
