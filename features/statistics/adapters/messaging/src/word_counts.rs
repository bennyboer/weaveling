use inbox::KeptHandler;
use messaging::{Failure, Message};
use scenes_contract::{
    DELETED, RESTORED, SceneDeletedDTO, SceneRestoredDTO, SceneTrashedDTO, TRASHED, WORDS_COUNTED,
    WordsCountedDTO,
};
use statistics_core::StatisticsCore;
use transactions::Transaction;

pub struct ProjectWordCountsListener {
    statistics: StatisticsCore,
}

impl ProjectWordCountsListener {
    pub fn new(statistics: StatisticsCore) -> Self {
        Self { statistics }
    }

    async fn keep(&self, transaction: &mut Transaction, message: &Message) -> Result<(), Failure> {
        match message.routing.to_string().as_str() {
            WORDS_COUNTED => {
                let counted: WordsCountedDTO = message.payload_as()?;
                self.statistics
                    .remember_word_count(
                        Some(transaction),
                        &counted.scene,
                        &counted.project,
                        counted.words,
                        counted.version,
                    )
                    .await?;
            }
            TRASHED => {
                let trashed: SceneTrashedDTO = message.payload_as()?;
                self.statistics
                    .note_trashing(Some(transaction), &trashed.scene, true, trashed.version)
                    .await?;
            }
            RESTORED => {
                let restored: SceneRestoredDTO = message.payload_as()?;
                self.statistics
                    .note_trashing(Some(transaction), &restored.scene, false, restored.version)
                    .await?;
            }
            DELETED => {
                let deleted: SceneDeletedDTO = message.payload_as()?;
                self.statistics
                    .forget_scene(Some(transaction), &deleted.scene, message.occurred_at)
                    .await?;
            }
            _ => {}
        }

        Ok(())
    }
}

#[async_trait::async_trait]
impl KeptHandler for ProjectWordCountsListener {
    const NAME: &'static str = "keep-word-counts";
    const LISTENS_TO: &'static [&'static str] = &[WORDS_COUNTED, TRASHED, RESTORED, DELETED];
    const TAKES_IN_TOGETHER: bool = true;

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        self.keep(transaction, message).await
    }

    /// Keeps only the newest count of each scene among those that waited together.
    async fn take_in_all(
        &self,
        transaction: &mut Transaction,
        messages: &[&Message],
    ) -> Result<(), Failure> {
        for message in messaging::without_the_superseded(messages, count_of) {
            self.keep(transaction, message).await?;
        }

        Ok(())
    }
}

/// Which scene a word count is of, and at which version.
fn count_of(message: &Message) -> Option<(String, u64)> {
    if message.routing.to_string() != WORDS_COUNTED {
        return None;
    }

    message
        .payload_as::<WordsCountedDTO>()
        .ok()
        .map(|counted| (counted.scene, counted.version))
}
