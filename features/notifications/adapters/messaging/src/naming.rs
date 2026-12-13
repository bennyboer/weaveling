use accounts_contract::{AccountEventDTO, LANGUAGE_CHOSEN, SIGNED_UP, SIGNED_UP_BY_INVITATION};
use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{NotificationsCore, Person, ProjectLink, ProjectName, SpokenLanguage};
use projects_contract::{DELETED, ProjectEventDTO, RENAMED, STARTED};
use speech::Language;
use transacting::Transaction;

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
    const WHEN_REFUSED: &'static str = "The notifications feature did not learn about a new sign-up. A notice cannot show this person's name.";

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
    const WHEN_REFUSED: &'static str = "The notifications feature did not learn which language an account speaks. Its mails may go out in another language.";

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
    const LISTENS_TO: &'static [&'static str] = &[STARTED, RENAMED, DELETED];
    const WHEN_REFUSED: &'static str = "A project's new name or its deletion did not reach the notifications feature. A notice may show the wrong project name, or stay listed after the project was deleted.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<ProjectEventDTO>(message)?;
        let project = ProjectLink::from(told.aggregate.id.as_str());

        match told.event.body {
            ProjectEventDTO::Started { name } | ProjectEventDTO::Renamed { name } => Ok(self
                .notifications
                .remember_project_name(
                    Some(transaction),
                    &ProjectName {
                        project,
                        version: Version::of(told.aggregate.version),
                        name,
                    },
                )
                .await?),
            ProjectEventDTO::Deleted => Ok(self
                .notifications
                .lay_project_tombstone(Some(transaction), &project, message.occurred_at)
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
