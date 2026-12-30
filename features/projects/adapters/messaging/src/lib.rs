mod abandoning;
mod access;
mod publishing;
mod rebuilding;
mod restatement;

pub use abandoning::DeleteAbandonedProjectListener;
pub use access::{RememberRolesListener, RememberStandingListener};
use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::EVERY_PROJECT;
use projects_core::{ProjectId, ProjectsCore};
pub use publishing::message_for;
pub use rebuilding::{PROJECT_CATALOG, PROJECT_CATALOG_SHAPE, ProjectCatalogRebuild};
pub use restatement::{PROJECT_RESTATEMENT, PROJECT_RESTATEMENT_SHAPE, ProjectRestatement};
use transactions::Transaction;

pub struct CatalogueProjectsListener {
    projects: ProjectsCore,
}

impl CatalogueProjectsListener {
    pub fn new(projects: ProjectsCore) -> Self {
        Self { projects }
    }
}

#[async_trait]
impl KeptHandler for CatalogueProjectsListener {
    const NAME: &'static str = "catalogue-project";
    const LISTENS_TO: &'static [&'static str] = &[EVERY_PROJECT];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        Ok(self
            .projects
            .catalogue(
                Some(transaction),
                &eventpublishing::aggregate_in::<ProjectId>(message)?,
            )
            .await?)
    }
}
