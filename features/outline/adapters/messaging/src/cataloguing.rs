use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outline_contract::{DISCARDED, SECTION_REMOVED, STARTED};
use outline_core::{OutlineId, OutlinesCore};
use transactions::Transaction;

pub struct CatalogueOutlinesListener {
    outlines: OutlinesCore,
}

impl CatalogueOutlinesListener {
    pub fn new(outlines: OutlinesCore) -> Self {
        Self { outlines }
    }
}

#[async_trait]
impl KeptHandler for CatalogueOutlinesListener {
    const NAME: &'static str = "catalogue-outline";
    const LISTENS_TO: &'static [&'static str] = &[STARTED, SECTION_REMOVED, DISCARDED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        Ok(self
            .outlines
            .catalogue(
                Some(transaction),
                &eventpublishing::aggregate_in::<OutlineId>(message)?,
            )
            .await?)
    }
}
