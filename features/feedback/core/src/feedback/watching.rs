use authorizing::Act;
use eventsourcing::{AccountId, Agent, AggregateId, ServiceError};
use transacting::Transaction;

use crate::about::Subject;
use crate::error::FeedbackError;
use crate::feedback::FeedbackCore;
use crate::link::ReadingCopyLink;
use crate::watches::{Watches, WatchesCommand};

impl FeedbackCore {
    /// Whether the agent watches the subject, so they are told of feedback given on it.
    /// Only an account that may read the subject's project watches it; for anyone else it is not there.
    pub async fn watching(&self, subject: &Subject, agent: &Agent) -> Result<bool, FeedbackError> {
        let account = self.watcher(subject, agent).await?;

        Ok(self.watches_of(&account).await?.watches(subject))
    }

    /// Starts watching the subject. Watching it already changes nothing.
    pub async fn watch(&self, subject: &Subject, agent: &Agent) -> Result<(), FeedbackError> {
        let account = self.watcher(subject, agent).await?;
        let watching = WatchesCommand::Watch {
            subject: subject.clone(),
        };

        self.watches_changed(&account, watching, agent).await
    }

    /// Stops watching the subject. Not watching it changes nothing.
    pub async fn stop_watching(
        &self,
        subject: &Subject,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        let account = self.watcher(subject, agent).await?;
        let stopping = WatchesCommand::StopWatching {
            subject: subject.clone(),
        };

        self.watches_changed(&account, stopping, agent).await
    }

    /// The account that watches, or would: the agent, where it is an account that may read the subject's project.
    /// A subject the feedback has not heard of lies in no project it knows, and is not there.
    async fn watcher(&self, subject: &Subject, agent: &Agent) -> Result<AccountId, FeedbackError> {
        let Agent::Account(account) = agent else {
            return Err(FeedbackError::ProjectNotThere);
        };
        let projects = self.projects_of(std::slice::from_ref(subject)).await?;
        let Some(project) = projects.first() else {
            return Err(FeedbackError::ProjectNotThere);
        };
        self.allowed(agent, Act::Read, project, FeedbackError::ProjectNotThere)
            .await?;

        Ok(account.clone())
    }

    async fn watches_of(&self, account: &AccountId) -> Result<Watches, FeedbackError> {
        match self
            .watches
            .latest(&AggregateId::from(account.to_string()))
            .await
        {
            Ok(standing) => Ok(standing.state),
            Err(ServiceError::NotFound { .. }) => Ok(Watches::default()),
            Err(failure) => Err(failure.into()),
        }
    }

    /// Starts whoever made a reading copy watching it, as the readings tell it was made;
    /// the readings let them make it, so they may watch it. Its listener calls this, in the transaction it hears in.
    pub async fn watch_reading_copy_made(
        &self,
        within: Option<&mut Transaction>,
        copy: &ReadingCopyLink,
        maker: &AccountId,
    ) -> Result<(), FeedbackError> {
        let watching = WatchesCommand::Watch {
            subject: Subject::ReadingCopy(copy.clone()),
        };
        let agent = Agent::Account(maker.clone());

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.watches_changed_within(transaction, maker, watching.clone(), &agent)
                .await
        })
    }

    /// Ends every watch on a subject that is gone, as the system, each account's in a transaction of its own.
    /// Asked again, it ends whatever watches are left.
    pub(crate) async fn stop_watches_on(&self, subject: &Subject) -> Result<(), FeedbackError> {
        let stopping = WatchesCommand::StopWatching {
            subject: subject.clone(),
        };
        for account in self.watchers.watchers_of(subject).await? {
            self.watches_changed(&account, stopping.clone(), &Agent::System)
                .await?;
        }

        Ok(())
    }

    /// Changes what the account watches. The list of who watches what follows from its events, apart from this.
    async fn watches_changed(
        &self,
        account: &AccountId,
        command: WatchesCommand,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            self.watches_changed_within(transaction, account, command.clone(), agent)
                .await
        })
    }

    async fn watches_changed_within(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        command: WatchesCommand,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        let key = AggregateId::from(account.to_string());
        match self
            .watches
            .execute(transaction, &key, command.clone(), agent)
            .await
        {
            Err(ServiceError::NotFound { .. }) => {
                self.watches
                    .begin(transaction, &key, command, agent)
                    .await?;
            }
            changed => {
                changed?;
            }
        }

        Ok(())
    }

    /// Keeps in the list what the account watches as its watches now stand;
    /// the listener of their events calls this, apart from the transaction they changed in.
    pub async fn catalogue_watches(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            let watched = match self
                .watches
                .latest_within(transaction, &AggregateId::from(account.to_string()))
                .await
            {
                Ok(standing) => standing.state.watched().to_vec(),
                Err(ServiceError::NotFound { .. }) => Vec::new(),
                Err(failure) => return Err(failure.into()),
            };
            self.watchers.keep(transaction, account, &watched).await?;

            Ok(())
        })
    }
}
