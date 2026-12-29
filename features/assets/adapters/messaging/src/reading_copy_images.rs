use assets_core::{AssetsCore, ProjectLink, ReadingCopyLink, ReadingCopyMade};
use async_trait::async_trait;
use eventsourcing::Version;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::context::PROJECT;
use readings_contract::{DELETED, EXTENDED, MADE, ReadingCopyEventDTO};
use readings_support::HearsReadingCopies;
use transactions::Transaction;

/// Records which images each reading copy shows, so an image is not deleted while a copy shows it,
/// and until when the copy is open, so a guest sees its images only while it is.
/// Only the images of the copy's own project are recorded.
/// When a copy is deleted, its images are no longer in use, and no late message can bring the uses back.
pub struct RememberReadingCopyImagesListener {
    assets: AssetsCore,
}

impl RememberReadingCopyImagesListener {
    pub fn new(assets: AssetsCore) -> Self {
        Self { assets }
    }
}

#[async_trait]
impl KeptHandler for RememberReadingCopyImagesListener {
    const NAME: &'static str = "assets-remember-reading-copy-images";
    const LISTENS_TO: &'static [&'static str] = &[MADE, EXTENDED, DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<ReadingCopyEventDTO>(message)?;
        let copy = ReadingCopyLink::from(told.aggregate.id.as_str());
        let project = || {
            eventpublishing::context_in(message)
                .get(PROJECT)
                .map(str::to_owned)
                .ok_or("a reading copy's message names no project")
        };

        match told.event.body {
            ReadingCopyEventDTO::Made {
                assets, open_until, ..
            } => {
                let project = project()?;
                Ok(self
                    .assets
                    .remember_reading_copy_uses(
                        Some(transaction),
                        ReadingCopyMade {
                            copy: &copy,
                            project: &ProjectLink::from(project.as_str()),
                            assets: &assets,
                            open_until: crate::reading_copy_images::moment_of(open_until)?,
                            version: Version::of(told.aggregate.version),
                        },
                    )
                    .await?)
            }
            ReadingCopyEventDTO::Extended { open_until, .. } => Ok(self
                .assets
                .remember_reading_copy_opening(
                    Some(transaction),
                    copy.as_str(),
                    &project()?,
                    crate::reading_copy_images::moment_of(open_until)?,
                    Version::of(told.aggregate.version),
                )
                .await?),
            ReadingCopyEventDTO::Deleted => Ok(self
                .assets
                .sweep_deleted_reading_copy(Some(transaction), &copy, message.occurred_at)
                .await?),
            _ => Err("this tells no reading copy made, extended or deleted".into()),
        }
    }
}

/// The moment a reading copy is open until, as the readings write it; none for no end.
fn moment_of(written: Option<String>) -> Result<Option<time::OffsetDateTime>, Failure> {
    match written {
        Some(until) => Ok(Some(
            clock::text::read(&until).ok_or("a reading copy is open until no time")?,
        )),
        None => Ok(None),
    }
}
