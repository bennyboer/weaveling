use accounts_core::AccountsCore;
use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::{
    DELETED, ProjectEventDTO, ProjectRestatedDTO, RESTATED, RESTORED, RestatedStandingDTO, TRASHED,
};
use projects_support::{CopyRebuilders, ProjectCopy};
use transactions::Transaction;

/// The accounts' copy of which projects are in the trash, rebuilt by the projects telling every project again.
pub const PROJECT_TRASH: ProjectCopy = ProjectCopy::new(
    "account-project-trash",
    &[<RememberTrashedProjectsListener as KeptHandler>::NAME],
    0,
    CopyRebuilders {
        chore: "rebuild-account-lists",
        start: "start-account-rebuilds",
        finish: "finish-account-rebuilds",
    },
);

pub struct RememberTrashedProjectsListener {
    accounts: AccountsCore,
}

impl RememberTrashedProjectsListener {
    pub fn new(accounts: AccountsCore) -> Self {
        Self { accounts }
    }
}

#[async_trait]
impl KeptHandler for RememberTrashedProjectsListener {
    const NAME: &'static str = "accounts-remember-trashed-projects";
    const LISTENS_TO: &'static [&'static str] = &[TRASHED, RESTORED, DELETED, RESTATED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        if message.routing.to_string() == RESTATED {
            return self.take_in_restated(transaction, message).await;
        }
        let told = eventpublishing::published_in::<ProjectEventDTO>(message)?;
        let project = told.aggregate.id;
        let in_the_trash = match told.event.body {
            ProjectEventDTO::Trashed { .. } => true,
            ProjectEventDTO::Restored => false,
            ProjectEventDTO::Deleted => {
                return Ok(self
                    .accounts
                    .forget_project(Some(transaction), &project, message.occurred_at)
                    .await?);
            }
            _ => return Err("this tells neither a trashing, a restoring nor a deletion".into()),
        };

        Ok(self
            .accounts
            .remember_trash(
                Some(transaction),
                &project,
                told.aggregate.version,
                in_the_trash,
            )
            .await?)
    }
}

impl RememberTrashedProjectsListener {
    /// Keeps whether a project told again is in the trash, or forgets one told again as deleted.
    async fn take_in_restated(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told: ProjectRestatedDTO = message.payload_as()?;
        let project = told.id;

        match told.standing {
            RestatedStandingDTO::Kept { in_the_trash, .. } => Ok(self
                .accounts
                .remember_trash(Some(transaction), &project, told.version, in_the_trash)
                .await?),
            RestatedStandingDTO::Deleted => Ok(self
                .accounts
                .forget_project(Some(transaction), &project, message.occurred_at)
                .await?),
        }
    }
}
