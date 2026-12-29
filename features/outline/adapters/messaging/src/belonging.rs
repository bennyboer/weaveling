use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outline_core::{Attachment, OutlinesCore};
use scenes_contract::{CREATED, SceneCreatedDTO};
use transactions::Transaction;

ideas_support::projects_of_ideas_listener!(
    RememberProjectsOfIdeasListener,
    OutlinesCore,
    "outline-remember-projects-of-ideas"
);

pub struct RememberProjectsOfScenesListener {
    outlines: OutlinesCore,
}

impl RememberProjectsOfScenesListener {
    pub fn new(outlines: OutlinesCore) -> Self {
        Self { outlines }
    }
}

#[async_trait]
impl KeptHandler for RememberProjectsOfScenesListener {
    const NAME: &'static str = "outline-remember-projects-of-scenes";
    const LISTENS_TO: &'static [&'static str] = &[CREATED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let created: SceneCreatedDTO = message.payload_as()?;

        Ok(self
            .outlines
            .remember_attachment_project(
                Some(transaction),
                &Attachment::scene(&created.scene),
                &created.project,
            )
            .await?)
    }
}
