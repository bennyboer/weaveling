mod access;
mod broadcasting;
mod publishing;
mod rebuilding;
mod sweeping;

pub use access::{RememberRolesListener, RememberStandingListener};
pub use broadcasting::{BroadcastIdeaChangesListener, LIVE};
pub use publishing::message_for;
pub use rebuilding::{IDEA_CATALOG, IDEA_CATALOG_SHAPE, IdeaCatalogRebuild};
pub use sweeping::{AT_MOST, DeleteOnProjectDeletedListener};

use async_trait::async_trait;
use ideas_contract::{CAPTURED, DELETED, RESTORED, RETITLED, TRASHED};
use ideas_core::{IdeaId, IdeasCore};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transactions::Transaction;

pub struct CatalogueIdeasListener {
    ideas: IdeasCore,
}

impl CatalogueIdeasListener {
    pub fn new(ideas: IdeasCore) -> Self {
        Self { ideas }
    }
}

#[async_trait]
impl KeptHandler for CatalogueIdeasListener {
    const NAME: &'static str = "catalogue-idea";
    const LISTENS_TO: &'static [&'static str] = &[CAPTURED, RETITLED, TRASHED, RESTORED, DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        Ok(self
            .ideas
            .catalogue(
                Some(transaction),
                &eventpublishing::aggregate_in::<IdeaId>(message)?,
            )
            .await?)
    }
}
