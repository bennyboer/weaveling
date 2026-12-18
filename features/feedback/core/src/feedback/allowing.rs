use std::collections::HashMap;

use authorizing::Act;
use eventsourcing::Agent;

use crate::about::{About, Subject};
use crate::catalog::{CataloguedFeedback, KnownReadingCopy};
use crate::comment::Mentioned;
use crate::error::FeedbackError;
use crate::feedback;
use crate::feedback::{Asked, COUNTED_AT_ONCE, FeedbackCore};
use crate::link::{ProjectLink, ReadingCopyLink};

/// As whom an agent reads the feedback they ask for: as one who may read its project, or as a guest let in to a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadAs {
    Reader,
    Guest,
}

impl FeedbackCore {
    /// Refuses unless the agent may act so in the project; a project they may not even read is not there for them.
    pub(crate) async fn allowed(
        &self,
        agent: &Agent,
        act: Act,
        project: &ProjectLink,
        refused: FeedbackError,
    ) -> Result<(), FeedbackError> {
        if self.may_not_read(agent, project).await? {
            return Err(FeedbackError::ProjectNotThere);
        }
        if act != Act::Read && !self.authorizer.may(agent, act, project.as_str()).await? {
            return Err(refused);
        }

        Ok(())
    }

    /// Refuses a remark from anyone but the project's owners and authors, who may write in it.
    /// Whoever asks may give feedback on the copy already, so a guest is told it is about remarks,
    /// not that the project is not there.
    pub(crate) async fn assert_may_remark_in(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<(), FeedbackError> {
        if self
            .authorizer
            .may(agent, Act::Write, project.as_str())
            .await?
        {
            Ok(())
        } else {
            Err(FeedbackError::RemarkedByAuthorsAlone)
        }
    }

    /// Whether the agent may read the project, as its members and the instance decide.
    pub(crate) async fn may_read(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<bool, FeedbackError> {
        Ok(self
            .authorizer
            .may(agent, Act::Read, project.as_str())
            .await?)
    }

    /// Whether the agent may not read the project, as its members and the instance decide.
    pub(crate) async fn may_not_read(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<bool, FeedbackError> {
        Ok(!self.may_read(agent, project).await?)
    }

    /// Refuses unless the agent may read what was asked, and tells how they come to it:
    /// as one who may read every project it lies in, or as a guest, asking of the subjects they were let in to alone.
    /// Someone without an account comes as a guest; an account that may not read a project comes as one,
    /// as far as it was let in.
    pub(crate) async fn readable(
        &self,
        asked: &Asked,
        agent: &Agent,
    ) -> Result<ReadAs, FeedbackError> {
        if let Agent::Guest(_) = agent {
            self.assert_asked_of_the_subject_joined(asked, agent)
                .await?;

            return Ok(ReadAs::Guest);
        }

        match self.assert_may_read_the_projects_asked(asked, agent).await {
            Ok(()) => Ok(ReadAs::Reader),
            Err(FeedbackError::ProjectNotThere) => {
                if !matches!(agent, Agent::Account(_)) {
                    return Err(FeedbackError::ProjectNotThere);
                }

                self.assert_asked_of_the_subject_joined(asked, agent)
                    .await?;

                Ok(ReadAs::Guest)
            }
            Err(refused) => Err(refused),
        }
    }

    /// Refuses unless the agent may read every project the feedback asked for lies in:
    /// the project named, or those the named reading copies were made of. A copy not heard of yet holds no feedback.
    /// Feedback asked for in neither could lie in any project, and is refused.
    pub(crate) async fn assert_may_read_the_projects_asked(
        &self,
        asked: &Asked,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        let projects: Vec<ProjectLink> = match (&asked.project, &asked.subjects) {
            (Some(project), _) => vec![ProjectLink::from(project.as_str())],
            (None, Some(subjects)) => self.projects_of(subjects).await?,
            (None, None) => return Err(FeedbackError::ProjectUnnamed),
        };
        for project in &projects {
            self.allowed(agent, Act::Read, project, FeedbackError::ProjectNotThere)
                .await?;
        }

        Ok(())
    }

    /// Refuses unless the agent may give feedback on a reading copy: as the copy's project lets them read it,
    /// or as a guest on a copy they were let in to, with or without an account.
    pub(crate) async fn assert_may_give_on(
        &self,
        agent: &Agent,
        copy: &ReadingCopyLink,
        project: &ProjectLink,
    ) -> Result<(), FeedbackError> {
        match agent {
            Agent::Guest(_) => match self.let_in_to(agent, copy).await? {
                true => Ok(()),
                false => Err(FeedbackError::ProjectNotThere),
            },
            _ => match self
                .allowed(agent, Act::Read, project, FeedbackError::ProjectNotThere)
                .await
            {
                Err(FeedbackError::ProjectNotThere) => {
                    if matches!(agent, Agent::Account(_)) && self.let_in_to(agent, copy).await? {
                        Ok(())
                    } else {
                        Err(FeedbackError::ProjectNotThere)
                    }
                }
                allowed => allowed,
            },
        }
    }

    /// The projects the subjects lie in, as far as the feedback heard of them.
    pub(crate) async fn projects_of(
        &self,
        subjects: &[Subject],
    ) -> Result<Vec<ProjectLink>, FeedbackError> {
        let copies: Vec<ReadingCopyLink> = subjects
            .iter()
            .filter_map(|subject| match subject {
                Subject::ReadingCopy(copy) => Some(copy.clone()),
                Subject::Feedback(_) => None,
            })
            .collect();
        let mut projects: Vec<ProjectLink> = self
            .copies
            .known(&copies)
            .await?
            .into_values()
            .map(|copy| copy.project)
            .collect();
        for subject in subjects {
            if let Subject::Feedback(piece) = subject
                && let Some(piece) = self.feedback.piece(piece).await?
            {
                projects.push(piece.project);
            }
        }
        projects.sort();
        projects.dedup();

        Ok(projects)
    }

    /// The reading copies feedback is given on, as the readings told of them, while they are open for it.
    /// A copy not heard of yet is not known to be open, nor which project it was made of; it is asked for again shortly.
    pub(crate) async fn open_reading_copies(
        &self,
        copies: &[ReadingCopyLink],
    ) -> Result<HashMap<ReadingCopyLink, KnownReadingCopy>, FeedbackError> {
        let now = self.clock.now();
        let known = self.copies.known(copies).await?;
        if copies.iter().any(|copy| !known.contains_key(copy)) {
            return Err(FeedbackError::ReadingCopyUnknown);
        }
        if known.values().any(|copy| !copy.is_open_at(now)) {
            return Err(FeedbackError::ReadingCopyClosed);
        }

        Ok(known)
    }

    /// Refuses unless the agent may see a piece: a guest without an account as far as they were let in,
    /// anyone who may read its project, and an account that may not as far as it was let in as a guest.
    pub(crate) async fn assert_may_see(
        &self,
        piece: &CataloguedFeedback,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        let visible = match agent {
            Agent::Guest(_) => self.visible_to_guest(piece, agent).await?,
            Agent::Account(_) => {
                self.may_read(agent, &piece.project).await?
                    || self.visible_to_guest(piece, agent).await?
            }
            Agent::Local | Agent::System => self.may_read(agent, &piece.project).await?,
        };
        if !visible {
            return Err(FeedbackError::FeedbackNotThere);
        }

        Ok(())
    }

    /// Refuses mentioning anyone who may not be mentioned on the subject: whoever may read the project,
    /// and whoever is offered there besides, as only they are named in it, and no name is told to whoever merely
    /// knows an id. A guest mentions nobody.
    pub(crate) async fn assert_mentioning_only_the_mentionable(
        &self,
        agent: &Agent,
        mentioned: Vec<Mentioned>,
        project: &ProjectLink,
        on: &Subject,
    ) -> Result<(), FeedbackError> {
        if mentioned.is_empty() {
            return Ok(());
        }
        if self.comes_as_a_guest(agent, project).await? {
            return Err(FeedbackError::MentionUnknown);
        }
        let mut besides: Option<Vec<Agent>> = None;
        for who in mentioned {
            let someone = Agent::from(&who);
            if let Mentioned::Account(_) = &who
                && self.may_read(&someone, project).await?
            {
                continue;
            }
            if besides.is_none() {
                besides = Some(self.givers_to_mention(project, on, &[]).await?);
            }
            if !besides
                .as_ref()
                .is_some_and(|offered| offered.contains(&someone))
            {
                return Err(FeedbackError::MentionUnknown);
            }
        }

        Ok(())
    }

    /// Refuses once the reading copy a piece lies in is closed, or not heard of; a piece on anything else is always open.
    pub(crate) async fn assert_still_open_for_feedback(
        &self,
        about: &About,
    ) -> Result<(), FeedbackError> {
        match feedback::reading_copy_of(about) {
            Some(copy) => self
                .open_reading_copies(std::slice::from_ref(&copy))
                .await
                .map(|_| ()),
            None => Ok(()),
        }
    }

    /// Refuses where more than `COUNTED_AT_ONCE` subjects, places or pieces are asked for at once.
    pub(crate) fn assert_within_counted_at_once(&self, asked: usize) -> Result<(), FeedbackError> {
        if asked > COUNTED_AT_ONCE {
            return Err(FeedbackError::TooManyCounted);
        }

        Ok(())
    }

    /// Refuses a piece about a passage that holds no words, as nothing could be pointed at.
    pub(crate) fn assert_about_something(&self, about: &About) -> Result<(), FeedbackError> {
        if !about.holds_something() {
            return Err(FeedbackError::PassageEmpty);
        }

        Ok(())
    }

    /// Refuses unless the agent may count what is pending where asked: a member who may read it,
    /// as a guest has no work to do on it.
    pub(crate) async fn assert_may_count_pending(
        &self,
        asked: &Asked,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        if self.readable(asked, agent).await? == ReadAs::Guest {
            return Err(FeedbackError::ProjectNotThere);
        }

        Ok(())
    }

    /// Refuses unless the agent may count on every subject: a guest without an account on what they were let in to,
    /// anyone who may read every project the subjects lie in, and an account that may not on what it was let in to.
    pub(crate) async fn assert_may_count_on(
        &self,
        subjects: &[Subject],
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        if let Agent::Guest(_) = agent {
            return self.assert_open_to_guest(subjects, agent).await;
        }

        match self.assert_may_read_the_projects_of(subjects, agent).await {
            Ok(()) => Ok(()),
            Err(FeedbackError::ProjectNotThere) => {
                if !matches!(agent, Agent::Account(_)) {
                    return Err(FeedbackError::ProjectNotThere);
                }

                self.assert_open_to_guest(subjects, agent).await
            }
            Err(refused) => Err(refused),
        }
    }

    /// Refuses unless the agent may read every project the subjects lie in.
    pub(crate) async fn assert_may_read_the_projects_of(
        &self,
        subjects: &[Subject],
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        for project in self.projects_of(subjects).await? {
            self.allowed(agent, Act::Read, &project, FeedbackError::ProjectNotThere)
                .await?;
        }

        Ok(())
    }
}
