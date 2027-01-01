use comments_core::CommentsCore;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outline_contract::{AttachmentDTO, OutlineStateDTO, STATE_CHANGED, SectionStateDTO};
use outline_support::ToldSection;
use transactions::Transaction;

/// Keeps each work's sections as its outline tells them, so comments can be narrowed to a section,
/// and forgets them once the outline is discarded.
pub struct KeepOutlinesListener {
    comments: CommentsCore,
}

impl KeepOutlinesListener {
    pub fn new(comments: CommentsCore) -> Self {
        Self { comments }
    }
}

#[async_trait::async_trait]
impl KeptHandler for KeepOutlinesListener {
    const NAME: &'static str = "comments-keep-outlines";
    const LISTENS_TO: &'static [&'static str] = &[STATE_CHANGED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told: OutlineStateDTO = message.payload_as()?;
        if told.discarded {
            return Ok(self
                .comments
                .forget_outline(Some(transaction), &told.project, message.occurred_at)
                .await?);
        }

        Ok(self
            .comments
            .remember_outline(
                Some(transaction),
                &told.project,
                &crate::outlines::to_told_sections(&told.sections),
                told.version,
            )
            .await?)
    }
}

fn to_told_sections(told: &[SectionStateDTO]) -> Vec<ToldSection> {
    told.iter()
        .map(|section| ToldSection {
            section: section.section.clone(),
            parent: section.parent.clone(),
            title: None,
            scenes: section
                .attachments
                .iter()
                .filter_map(|attachment| match attachment {
                    AttachmentDTO::Scene { id } => Some(id.clone()),
                    AttachmentDTO::Idea { .. } => None,
                })
                .collect(),
        })
        .collect()
}
