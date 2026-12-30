use accounts_contract::{AccountEventDTO, LANGUAGE_CHOSEN, SIGNED_UP, SIGNED_UP_BY_INVITATION};
use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{HearsProjects, NotificationsCore, Person, SpokenLanguage};
use projects_contract::{
    DELETED, ProjectEventDTO, ProjectRestatedDTO, RENAMED, RESTATED, RestatedStandingDTO, STARTED,
};
use projects_support::{CopyRebuilders, ProjectCopy};
use speech::Language;
use transactions::Transaction;

pub struct RememberWhoSignedUpListener {
    notifications: NotificationsCore,
}

impl RememberWhoSignedUpListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for RememberWhoSignedUpListener {
    const NAME: &'static str = "notifications-remember-who-signed-up";
    const LISTENS_TO: &'static [&'static str] = &[SIGNED_UP, SIGNED_UP_BY_INVITATION];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let (AccountEventDTO::SignedUp { personal }
        | AccountEventDTO::SignedUpByInvitation { personal }) = told.event.body
        else {
            return Err("this is no sign-up".into());
        };

        Ok(self
            .notifications
            .remember_person(
                Some(transaction),
                &Person {
                    account: AccountId::from(told.aggregate.id),
                    name: personal.name,
                    email: EmailAddress::new(&personal.email)?,
                },
            )
            .await?)
    }
}

pub struct RememberLanguagesListener {
    notifications: NotificationsCore,
}

impl RememberLanguagesListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for RememberLanguagesListener {
    const NAME: &'static str = "notifications-remember-languages";
    const LISTENS_TO: &'static [&'static str] = &[LANGUAGE_CHOSEN];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let AccountEventDTO::LanguageChosen { language } = told.event.body else {
            return Err("this tells no language chosen".into());
        };
        let Some(language) = Language::told(&language) else {
            return Err("Weaveling does not speak this language".into());
        };

        Ok(self
            .notifications
            .remember_language(
                Some(transaction),
                &SpokenLanguage {
                    account: AccountId::from(told.aggregate.id),
                    version: Version::of(told.aggregate.version),
                    language,
                },
            )
            .await?)
    }
}

/// The notifications' copy of the names projects go by, rebuilt by the projects telling every project again.
pub const PROJECT_NAMES: ProjectCopy = ProjectCopy::new(
    "notification-project-names",
    &[<RememberProjectNamesListener as KeptHandler>::NAME],
    0,
    CopyRebuilders {
        chore: "rebuild-notification-lists",
        start: "start-notification-rebuilds",
        finish: "finish-notification-rebuilds",
    },
);

pub struct RememberProjectNamesListener {
    notifications: NotificationsCore,
}

impl RememberProjectNamesListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for RememberProjectNamesListener {
    const NAME: &'static str = "notifications-remember-project-names";
    const LISTENS_TO: &'static [&'static str] = &[STARTED, RENAMED, DELETED, RESTATED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        if message.routing.to_string() == RESTATED {
            return self.take_in_restated(transaction, message).await;
        }
        let told = eventpublishing::published_in::<ProjectEventDTO>(message)?;
        let project = told.aggregate.id.as_str();

        match told.event.body {
            ProjectEventDTO::Started { name } | ProjectEventDTO::Renamed { name } => Ok(self
                .notifications
                .remember_project_name(
                    Some(transaction),
                    project,
                    &name,
                    Version::of(told.aggregate.version),
                )
                .await?),
            ProjectEventDTO::Deleted => Ok(self
                .notifications
                .forget_project(Some(transaction), project, message.occurred_at)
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

impl RememberProjectNamesListener {
    /// Keeps the name of a project told again, or forgets a project told again as deleted.
    async fn take_in_restated(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told: ProjectRestatedDTO = message.payload_as()?;

        match told.standing {
            RestatedStandingDTO::Kept { name, .. } => Ok(self
                .notifications
                .remember_project_name(
                    Some(transaction),
                    &told.id,
                    &name,
                    Version::of(told.version),
                )
                .await?),
            RestatedStandingDTO::Deleted => Ok(self
                .notifications
                .forget_project(Some(transaction), &told.id, message.occurred_at)
                .await?),
        }
    }
}
