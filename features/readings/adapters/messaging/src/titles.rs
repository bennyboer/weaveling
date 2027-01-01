use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::{DELETED, ProjectEventDTO, RENAMED, STARTED};
use readings_core::ReadingsCore;
use transactions::Transaction;

pub struct KeepWorkTitlesListener {
    readings: ReadingsCore,
}

impl KeepWorkTitlesListener {
    pub fn new(readings: ReadingsCore) -> Self {
        Self { readings }
    }
}

#[async_trait::async_trait]
impl KeptHandler for KeepWorkTitlesListener {
    const NAME: &'static str = "readings-keep-work-titles";
    const LISTENS_TO: &'static [&'static str] = &[STARTED, RENAMED, DELETED];

    /// Keeps the project's name as its work's title, or forgets the work once the project is deleted.
    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<ProjectEventDTO>(message)?;
        let project = told.aggregate.id.as_str();

        match told.event.body {
            ProjectEventDTO::Started { name } | ProjectEventDTO::Renamed { name } => Ok(self
                .readings
                .remember_work_title(Some(transaction), project, &name, told.aggregate.version)
                .await?),
            ProjectEventDTO::Deleted => Ok(self
                .readings
                .forget_work(Some(transaction), project, message.occurred_at)
                .await?),
            ProjectEventDTO::DetailsChanged { .. }
            | ProjectEventDTO::QuotationChanged { .. }
            | ProjectEventDTO::Trashed { .. }
            | ProjectEventDTO::Restored => {
                Err("this tells neither a project's name nor that it was deleted".into())
            }
        }
    }
}
