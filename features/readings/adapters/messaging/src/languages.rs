use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::{DETAILS_CHANGED, ProjectEventDTO};
use readings_core::ReadingsCore;
use transactions::Transaction;

pub struct KeepWorkLanguagesListener {
    readings: ReadingsCore,
}

impl KeepWorkLanguagesListener {
    pub fn new(readings: ReadingsCore) -> Self {
        Self { readings }
    }
}

#[async_trait::async_trait]
impl KeptHandler for KeepWorkLanguagesListener {
    const NAME: &'static str = "readings-keep-work-languages";
    const LISTENS_TO: &'static [&'static str] = &[DETAILS_CHANGED];

    /// Keeps the language the project's details name as the language its work is written in.
    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<ProjectEventDTO>(message)?;
        let project = told.aggregate.id.as_str();

        match told.event.body {
            ProjectEventDTO::DetailsChanged { language, .. } => Ok(self
                .readings
                .remember_work_language(
                    Some(transaction),
                    project,
                    language.as_deref(),
                    told.aggregate.version,
                )
                .await?),
            ProjectEventDTO::Started { .. }
            | ProjectEventDTO::Renamed { .. }
            | ProjectEventDTO::QuotationChanged { .. }
            | ProjectEventDTO::Trashed { .. }
            | ProjectEventDTO::Restored
            | ProjectEventDTO::Deleted => Err("this does not tell a project's details".into()),
        }
    }
}
