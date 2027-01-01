use std::convert::Infallible;

use eventsourcing::{AccountId, Agent, AggregateId, ServiceError};
use transactions::Transaction;

use std::collections::HashMap;

use crate::about::Subject;
use crate::catalog::CataloguedFeedback;
use crate::comment::Mentioned;
use crate::error::FeedbackError;
use crate::feedback::{FeedbackCore, limit};
use crate::id::{FeedbackId, SubmissionId};
use crate::link::{ProjectLink, ReadingCopyLink};
use crate::piece::{GuestGiver, SharedSubject, Submission, Visibility, Watcher};
use crate::watches::{WATCHES_KIND, Watches, WatchesCommand};

impl FeedbackCore {
    /// Whether the agent watches the subject, so they are told of feedback given on it.
    /// Only an account that may read the subject's project watches it; for anyone else it is not there.
    pub async fn watching(&self, subject: &Subject, agent: &Agent) -> Result<bool, FeedbackError> {
        let account = self.watcher(subject, agent).await?;

        Ok(self.watches_of(&account).await?.watches(subject))
    }

    /// The subjects the account watches, among those asked, in the order asked.
    /// It must be an account that may read every project the subjects lie in. At most `COUNTED_AT_ONCE` are asked at once.
    pub async fn watched_among(
        &self,
        subjects: Vec<Subject>,
        agent: &Agent,
    ) -> Result<Vec<Subject>, FeedbackError> {
        limit::assert_within(subjects.len())?;
        let Agent::Account(account) = agent else {
            return Err(FeedbackError::ProjectNotThere);
        };
        self.assert_may_read_the_projects_of(&subjects, agent)
            .await?;
        let watches = self.watches_of(account).await?;

        Ok(subjects
            .into_iter()
            .filter(|subject| watches.watches(subject))
            .collect())
    }

    /// Starts watching the subject. Watching it already changes nothing.
    pub async fn watch(&self, subject: &Subject, agent: &Agent) -> Result<(), FeedbackError> {
        let account = self.watcher(subject, agent).await?;
        let watching = WatchesCommand::Watch {
            subject: subject.clone(),
        };

        self.change_watches(&account, watching, agent).await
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

        self.change_watches(&account, stopping, agent).await
    }

    /// The account that watches, or would: the agent, where it is an account that may read the subject's project.
    /// A subject the feedback has not heard of lies in no project it knows, and is not there.
    async fn watcher(&self, subject: &Subject, agent: &Agent) -> Result<AccountId, FeedbackError> {
        let Agent::Account(account) = agent else {
            return Err(FeedbackError::ProjectNotThere);
        };
        let projects = self
            .projects_of(None, std::slice::from_ref(subject))
            .await?;
        let Some(project) = projects.first() else {
            return Err(FeedbackError::ProjectNotThere);
        };
        self.assert_may_read(agent, project).await?;

        Ok(account.clone())
    }

    async fn watches_of(&self, account: &AccountId) -> Result<Watches, FeedbackError> {
        Ok(self
            .watches
            .latest_if_any(None, &AggregateId::from(account.to_string()))
            .await?
            .map(|standing| standing.state)
            .unwrap_or_default())
    }

    /// Starts whoever made a reading copy watching it, as the readings tell it was made.
    /// A copy deleted by then is watched by nobody, as its sweep may have gone before.
    /// A copy not heard of yet is refused, to be tried again once it is known with its project.
    /// Then a maker who left the project meanwhile, and no longer reads it, watches nothing,
    /// and one who leaves later has the watch ended with the others of the project.
    /// Its listener calls this, in the transaction it hears in.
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

        transactions::joining!(&*self.transactions, within, |transaction| {
            if self
                .reading_copies
                .kept
                .is_deleted(Some(&mut *transaction), copy.as_str())
                .await?
            {
                return Ok(());
            }
            let Some(known) = self
                .known_reading_copies(Some(&mut *transaction), std::slice::from_ref(copy))
                .await?
                .remove(copy)
            else {
                return Err(FeedbackError::ReadingCopyUnknown);
            };
            if !self
                .may_read(Some(&mut *transaction), &agent, &known.project)
                .await?
            {
                return Ok(());
            }

            self.change_watches_within(transaction, maker, watching.clone(), &agent)
                .await
        })
    }

    /// Ends every watch an account held in a project it left or was removed from, as the system,
    /// so nothing of a project it no longer reads is kept for it; coming back, it starts with nothing watched.
    /// It is called in the transaction the leaving is kept in.
    pub(crate) async fn stop_watching_in(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        project: &ProjectLink,
    ) -> Result<(), FeedbackError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            for subject in self.watched_within(transaction, account).await? {
                if self
                    .projects_of(Some(&mut *transaction), std::slice::from_ref(&subject))
                    .await?
                    .contains(project)
                {
                    let stopping = WatchesCommand::StopWatching { subject };
                    self.change_watches_within(transaction, account, stopping, &Agent::System)
                        .await?;
                }
            }

            Ok(())
        })
    }

    /// Ends the watches an account held on the threads in a reading copy it was let in to as a guest, as the system,
    /// once it is shut out of the copy or forgotten there, so it is told nothing more of a copy it no longer reads.
    /// A thread in a project it may read stays watched. It is called in the transaction the guests are heard in.
    pub(crate) async fn stop_watching_threads_in(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        copy: &ReadingCopyLink,
    ) -> Result<(), FeedbackError> {
        let as_agent = Agent::Account(account.clone());
        for subject in self.watched_within(transaction, account).await? {
            let Subject::Feedback(root) = &subject else {
                continue;
            };
            let Some(root) = self.feedback.piece(Some(&mut *transaction), root).await? else {
                continue;
            };
            if crate::feedback::reading_copy_of(&root.about).as_ref() != Some(copy)
                || self
                    .may_read(Some(&mut *transaction), &as_agent, &root.project)
                    .await?
            {
                continue;
            }
            let stopping = WatchesCommand::StopWatching { subject };
            self.change_watches_within(transaction, account, stopping, &Agent::System)
                .await?;
        }

        Ok(())
    }

    /// What the account watches, as its watches stand within a transaction.
    async fn watched_within(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Vec<Subject>, FeedbackError> {
        Ok(self
            .watches
            .latest_if_any(
                Some(&mut *transaction),
                &AggregateId::from(account.to_string()),
            )
            .await?
            .map(|standing| standing.state.watched().to_vec())
            .unwrap_or_default())
    }

    /// Forgets everything a deleted account watched, completely: its watches' events and what the list holds for it.
    /// Its listener calls this, in the transaction it hears the deletion in.
    pub async fn forget_watches_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<(), FeedbackError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.watch_store
                .forget(
                    transaction,
                    &AggregateId::from(account.to_string()),
                    WATCHES_KIND,
                )
                .await
                .map_err(ServiceError::<Infallible>::Store)?;
            self.watchers.keep(transaction, account, &[]).await?;

            Ok(())
        })
    }

    /// The submission the drafts are submitted in, one for each subject they are given on, as whoever watches it is told:
    /// how many comments and remarks it holds there, the accounts that watch it and may still read it,
    /// but neither whoever gave it nor anyone it mentions, as a mention is told once, as the mention,
    /// and whoever gave it, where they are a guest to its project.
    pub(crate) async fn submissions_of(
        &self,
        drafts: &[CataloguedFeedback],
        agent: &Agent,
    ) -> Result<HashMap<Subject, Submission>, FeedbackError> {
        let mentioned: Vec<AccountId> = drafts
            .iter()
            .flat_map(CataloguedFeedback::mentioned)
            .filter_map(|who| match who {
                Mentioned::Account(account) => Some(account),
                Mentioned::Guest(_) => None,
            })
            .collect();
        let mut submissions: HashMap<Subject, Submission> = HashMap::new();
        for draft in drafts {
            let subject = draft.about.subject();
            if !submissions.contains_key(&subject) {
                let watchers = self
                    .watchers_to_tell(&subject, &draft.project, agent, &mentioned)
                    .await?;
                submissions.insert(
                    subject.clone(),
                    Submission {
                        id: SubmissionId::generate(self.clock.now()),
                        subject: subject.clone(),
                        comments: 0,
                        remarks: 0,
                        watchers,
                        by_a_guest: self.as_a_guest_giver(agent, &draft.project).await?,
                    },
                );
            }
            if let Some(submission) = submissions.get_mut(&subject) {
                match draft.visibility {
                    Visibility::Members => submission.comments += 1,
                    Visibility::Readers => submission.remarks += 1,
                }
            }
        }

        Ok(submissions)
    }

    /// The submission a reply is sent in, alone, on its thread, as whoever watches the thread is told:
    /// one comment, the accounts that watch it and may still read it, but neither whoever replies
    /// nor anyone the reply mentions, and whoever replies, where they are a guest to its project.
    pub(crate) async fn reply_submission(
        &self,
        thread: &Subject,
        project: &ProjectLink,
        mentioned: &[Mentioned],
        agent: &Agent,
    ) -> Result<Submission, FeedbackError> {
        let mentioned: Vec<AccountId> = mentioned
            .iter()
            .filter_map(|who| match who {
                Mentioned::Account(account) => Some(account.clone()),
                Mentioned::Guest(_) => None,
            })
            .collect();

        Ok(Submission {
            id: SubmissionId::generate(self.clock.now()),
            subject: thread.clone(),
            comments: 1,
            remarks: 0,
            watchers: self
                .watchers_to_tell(thread, project, agent, &mentioned)
                .await?,
            by_a_guest: self.as_a_guest_giver(agent, project).await?,
        })
    }

    /// Whoever gives feedback in a project as a guest to it, as a submission names them:
    /// a guest without an account by the name they go by, where it is known, and an account outside the project
    /// by its own; none for anyone who may read the project.
    async fn as_a_guest_giver(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<Option<GuestGiver>, FeedbackError> {
        if !self.comes_as_a_guest(agent, project).await? {
            return Ok(None);
        }

        Ok(Some(GuestGiver {
            name: match agent {
                Agent::Guest(_) => self.name_of(agent).await?,
                Agent::Account(_) | Agent::Local | Agent::System => None,
            },
        }))
    }

    /// Whoever watches the subject and is to be told of feedback given on it, neither whoever gave it
    /// nor anyone it mentions, as a mention is told once, as the mention: those that may still read its project,
    /// and in the thread of a piece of their own, an account outside the project while it was let in to the copy
    /// that piece is given in, and it is still open, as it reads every reply there.
    async fn watchers_to_tell(
        &self,
        subject: &Subject,
        project: &ProjectLink,
        agent: &Agent,
        mentioned: &[AccountId],
    ) -> Result<Vec<Watcher>, FeedbackError> {
        let root = match subject {
            Subject::Feedback(root) => self.feedback.piece(None, root).await?,
            Subject::ReadingCopy(_) => None,
        };
        let mut watchers = Vec::new();
        for watcher in self.watchers.watchers_of(subject).await? {
            let as_agent = Agent::Account(watcher.clone());
            if as_agent == *agent || mentioned.contains(&watcher) {
                continue;
            }
            if self.may_read(None, &as_agent, project).await? {
                watchers.push(Watcher::Account(watcher));
                continue;
            }
            let Some(root) = &root else {
                continue;
            };
            if let Some(copy) = crate::feedback::reading_copy_of(&root.about)
                && self.own_on_the_subject_joined(root, &as_agent).await?
            {
                watchers.push(Watcher::AccountAsGuest {
                    account: watcher,
                    subject: SharedSubject::ReadingCopy(copy),
                });
            }
        }
        watchers.sort_by_key(|watcher| watcher.account().to_string());

        Ok(watchers)
    }

    /// Starts whoever gave a piece watching its thread, so they are told of the replies on it:
    /// a comment's or a remark's own, or the thread a reply was sent in, as the submission it was given in names it.
    /// A thread deleted by then is watched by nobody, as the watches on it may have been ended before.
    /// Its listener calls this, in the transaction it hears the piece submitted in.
    pub async fn watch_thread_written_in(
        &self,
        within: Option<&mut Transaction>,
        thread: FeedbackId,
        writer: &AccountId,
    ) -> Result<(), FeedbackError> {
        let watching = WatchesCommand::Watch {
            subject: Subject::Feedback(thread),
        };
        let agent = Agent::Account(writer.clone());

        transactions::joining!(&*self.transactions, within, |transaction| {
            if self.is_gone_within(transaction, &thread).await? {
                return Ok(());
            }

            self.change_watches_within(transaction, writer, watching.clone(), &agent)
                .await
        })
    }

    /// Whether a piece is deleted, or was never begun, as its events stand within a transaction.
    async fn is_gone_within(
        &self,
        transaction: &mut Transaction,
        piece: &FeedbackId,
    ) -> Result<bool, FeedbackError> {
        Ok(self
            .service
            .latest_if_any(Some(&mut *transaction), piece)
            .await?
            .is_none_or(|standing| standing.state.is_deleted()))
    }

    /// Ends every watch on the thread of a piece deleted, as the system, so nobody keeps watching a thread that is gone.
    /// Its listener calls this as the piece is deleted; asked again, it ends whatever watches are left.
    pub async fn stop_watching_thread_of(&self, piece: FeedbackId) -> Result<(), FeedbackError> {
        self.stop_watches_on(&Subject::Feedback(piece)).await
    }

    /// Ends every watch on a subject that is gone, as the system, each account's in a transaction of its own.
    /// Asked again, it ends whatever watches are left.
    pub(crate) async fn stop_watches_on(&self, subject: &Subject) -> Result<(), FeedbackError> {
        let stopping = WatchesCommand::StopWatching {
            subject: subject.clone(),
        };
        for account in self.watchers.watchers_of(subject).await? {
            self.change_watches(&account, stopping.clone(), &Agent::System)
                .await?;
        }

        Ok(())
    }

    /// Changes what the account watches. The list of who watches what follows from its events, apart from this.
    async fn change_watches(
        &self,
        account: &AccountId,
        command: WatchesCommand,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.change_watches_within(transaction, account, command.clone(), agent)
                .await
        })
    }

    async fn change_watches_within(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        command: WatchesCommand,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        let key = AggregateId::from(account.to_string());
        if self
            .watches
            .execute_if_any(transaction, &key, command.clone(), agent)
            .await?
            .is_none()
        {
            self.watches
                .begin(transaction, &key, command, agent)
                .await?;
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
        transactions::joining!(&*self.transactions, within, |transaction| {
            let watched = self.watched_within(transaction, account).await?;
            self.watchers.keep(transaction, account, &watched).await?;

            Ok(())
        })
    }
}
