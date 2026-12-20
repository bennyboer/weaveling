use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::{DETAILS_CHANGED, ProjectEventDTO};
use readings_core::ReadingsCore;
use transacting::Transaction;

pub struct KeepBookLanguagesListener {
    readings: ReadingsCore,
}

impl KeepBookLanguagesListener {
    pub fn new(readings: ReadingsCore) -> Self {
        Self { readings }
    }
}

#[async_trait::async_trait]
impl KeptHandler for KeepBookLanguagesListener {
    const NAME: &'static str = "readings-keep-book-languages";
    const LISTENS_TO: &'static [&'static str] = &[DETAILS_CHANGED];
    const WHEN_REFUSED: &'static str = "A project's details did not reach the readings feature. The book and copies made from now on may be marked with the work's old language.";

    /// Keeps the language the project's details name as the language its book is written in.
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
                .remember_book_language(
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
