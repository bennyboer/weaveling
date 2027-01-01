use comments_core::{CommentsCore, SceneLink, SectionLink, ToldSection};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outline_contract::{AttachmentDTO, OutlineStateDTO, STATE_CHANGED, SectionStateDTO};
use transactions::Transaction;

/// Keeps each work's sections as its outline tells them, so comments can be narrowed to a section;
/// a discarded outline is kept without sections.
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
        let sections = match told.discarded {
            true => Vec::new(),
            false => crate::outlines::to_told_sections(&told.sections),
        };

        Ok(self
            .comments
            .remember_outline(Some(transaction), &told.project, &sections, told.version)
            .await?)
    }
}

fn to_told_sections(told: &[SectionStateDTO]) -> Vec<ToldSection> {
    told.iter()
        .map(|section| ToldSection {
            section: SectionLink::from(section.section.as_str()),
            parent: section.parent.as_deref().map(SectionLink::from),
            scenes: section
                .attachments
                .iter()
                .filter_map(|attachment| match attachment {
                    AttachmentDTO::Scene { id } => Some(SceneLink::from(id.as_str())),
                    AttachmentDTO::Idea { .. } => None,
                })
                .collect(),
        })
        .collect()
}
