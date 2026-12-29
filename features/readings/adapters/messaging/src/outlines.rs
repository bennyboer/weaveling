use inbox::KeptHandler;
use messaging::{Failure, Message};
use outline_contract::{OutlineStateDTO, STATE_CHANGED};
use readings_core::ReadingsCore;
use transactions::Transaction;

use crate::transformer;

pub struct KeepOutlinesListener {
    readings: ReadingsCore,
}

impl KeepOutlinesListener {
    pub fn new(readings: ReadingsCore) -> Self {
        Self { readings }
    }
}

#[async_trait::async_trait]
impl KeptHandler for KeepOutlinesListener {
    const NAME: &'static str = "readings-keep-outlines";
    const LISTENS_TO: &'static [&'static str] = &[STATE_CHANGED];

    /// Keeps the outline as it was told, or forgets the book once its outline is discarded.
    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told: OutlineStateDTO = message.payload_as()?;
        if told.discarded {
            return Ok(self
                .readings
                .forget_book(Some(transaction), &told.project, message.occurred_at)
                .await?);
        }

        Ok(self
            .readings
            .remember_outline(
                Some(transaction),
                &told.project,
                &transformer::to_told_sections(&told.sections),
                told.version,
            )
            .await?)
    }
}
