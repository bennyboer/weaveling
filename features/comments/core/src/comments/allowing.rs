use std::collections::HashMap;

use authorizing::{Act, Verdict};
use eventsourcing::Agent;
use transactions::Transaction;

use crate::about::{About, Subject};
use crate::catalog::{CataloguedComment, KnownReadingCopy};
use crate::comment::Mentioned;
use crate::comments;
use crate::comments::{Asked, CommentsCore};
use crate::error::CommentsError;
use crate::link::{ProjectLink, ReadingCopyLink};

/// As whom an agent reads the comments they ask for: as one who may read its project, or as a guest let in to a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadAs {
    Reader,
    Guest,
}

impl CommentsCore {
    /// Refuses unless the agent may act so in the project; a project they may not even read is not there for them.
    pub(crate) async fn assert_may(
        &self,
        agent: &Agent,
        act: Act,
        project: &ProjectLink,
        refused: CommentsError,
    ) -> Result<(), CommentsError> {
        match self
            .authorizer
            .verdict(None, agent, act, project.as_str())
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(refused),
            Verdict::NotThere => Err(CommentsError::ProjectNotThere),
        }
    }

    /// Refuses unless the agent may read the project; one they may not read is not there for them.
    pub(crate) async fn assert_may_read(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<(), CommentsError> {
        self.assert_may(agent, Act::Read, project, CommentsError::ProjectNotThere)
            .await
    }

    /// Refuses a comment for the readers from anyone but the project's owners and authors, who may write in it.
    /// Whoever asks may give comments on the copy already, so a guest is told it is about comments for the readers,
    /// not that the project is not there.
    pub(crate) async fn assert_may_write_for_the_readers_in(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<(), CommentsError> {
        if self
            .authorizer
            .may(None, agent, Act::Write, project.as_str())
            .await?
        {
            Ok(())
        } else {
            Err(CommentsError::ReadersWrittenForByAuthorsAlone)
        }
    }

    /// Refuses a comment for its writer alone from a guest, whose comments the members always see.
    pub(crate) async fn assert_may_write_for_themselves_in(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<(), CommentsError> {
        match self.comes_as_a_guest(agent, project).await? {
            true => Err(CommentsError::OnlyMeByMembersAlone),
            false => Ok(()),
        }
    }

    /// Whether the agent may read the project, as its members and the instance decide.
    /// A caller holding a transaction passes it, so the answer needs no second connection.
    pub(crate) async fn may_read(
        &self,
        within: Option<&mut Transaction>,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<bool, CommentsError> {
        Ok(self
            .authorizer
            .may(within, agent, Act::Read, project.as_str())
            .await?)
    }

    /// Whether the agent may not read the project, as its members and the instance decide.
    pub(crate) async fn may_not_read(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<bool, CommentsError> {
        Ok(!self.may_read(None, agent, project).await?)
    }

    /// Refuses unless the agent may read what was asked, and tells how they come to it:
    /// as one who may read every project it lies in, or as a guest, asking of the subjects they were let in to alone.
    /// Someone without an account comes as a guest; an account that may not read a project comes as one,
    /// as far as it was let in.
    pub(crate) async fn readable(
        &self,
        asked: &Asked,
        agent: &Agent,
    ) -> Result<ReadAs, CommentsError> {
        if let Agent::Guest(_) = agent {
            self.assert_asked_of_the_subject_joined(asked, agent)
                .await?;

            return Ok(ReadAs::Guest);
        }

        match self.assert_may_read_the_projects_asked(asked, agent).await {
            Ok(()) => Ok(ReadAs::Reader),
            Err(CommentsError::ProjectNotThere) => {
                if !matches!(agent, Agent::Account(_)) {
                    return Err(CommentsError::ProjectNotThere);
                }

                self.assert_asked_of_the_subject_joined(asked, agent)
                    .await?;

                Ok(ReadAs::Guest)
            }
            Err(refused) => Err(refused),
        }
    }

    /// Refuses unless the agent may read every project the comments asked for lies in:
    /// the project named, or those the named reading copies were made of. A copy not heard of yet holds no comments.
    /// Comments asked for in neither could lie in any project, and is refused.
    pub(crate) async fn assert_may_read_the_projects_asked(
        &self,
        asked: &Asked,
        agent: &Agent,
    ) -> Result<(), CommentsError> {
        let projects: Vec<ProjectLink> = match (&asked.project, &asked.subjects) {
            (Some(project), _) => vec![ProjectLink::from(project.as_str())],
            (None, Some(subjects)) => self.projects_of(None, subjects).await?,
            (None, None) => return Err(CommentsError::ProjectUnnamed),
        };
        for project in &projects {
            self.assert_may_read(agent, project).await?;
        }

        Ok(())
    }

    /// Refuses unless the agent may give comments on a reading copy: as the copy's project lets them read it,
    /// or as a guest on a copy they were let in to, with or without an account.
    pub(crate) async fn assert_may_give_on(
        &self,
        agent: &Agent,
        reading_copy: &ReadingCopyLink,
        project: &ProjectLink,
    ) -> Result<(), CommentsError> {
        match agent {
            Agent::Guest(_) => match self.let_in_while_open(agent, reading_copy).await? {
                true => Ok(()),
                false => Err(CommentsError::ProjectNotThere),
            },
            _ => match self.assert_may_read(agent, project).await {
                Err(CommentsError::ProjectNotThere) => {
                    if matches!(agent, Agent::Account(_))
                        && self.let_in_while_open(agent, reading_copy).await?
                    {
                        Ok(())
                    } else {
                        Err(CommentsError::ProjectNotThere)
                    }
                }
                allowed => allowed,
            },
        }
    }

    /// The projects the subjects lie in, as far as the comments heard of them.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    pub(crate) async fn projects_of(
        &self,
        mut within: Option<&mut Transaction>,
        subjects: &[Subject],
    ) -> Result<Vec<ProjectLink>, CommentsError> {
        let reading_copies: Vec<ReadingCopyLink> = subjects
            .iter()
            .filter_map(|subject| match subject {
                Subject::ReadingCopy(reading_copy) => Some(reading_copy.clone()),
                Subject::Comment(_) | Subject::LiveWork(_) => None,
            })
            .collect();
        let mut projects: Vec<ProjectLink> = self
            .known_reading_copies(within.as_deref_mut(), &reading_copies)
            .await?
            .into_values()
            .map(|reading_copy| reading_copy.project)
            .collect();
        for subject in subjects {
            if let Subject::LiveWork(project) = subject {
                projects.push(project.clone());
            }
            if let Subject::Comment(piece) = subject
                && let Some(piece) = self.comments.piece(within.as_deref_mut(), piece).await?
            {
                projects.push(piece.project);
            }
        }
        projects.sort();
        projects.dedup();

        Ok(projects)
    }

    /// The reading copies comments are given on, as the readings told of them, while they are open for it.
    /// A copy not heard of yet is not known to be open, nor which project it was made of, and is refused.
    /// A caller about to write passes its transaction, so a copy closing meanwhile is not missed.
    pub(crate) async fn open_reading_copies(
        &self,
        within: Option<&mut Transaction>,
        reading_copies: &[ReadingCopyLink],
    ) -> Result<HashMap<ReadingCopyLink, KnownReadingCopy>, CommentsError> {
        let now = self.clock.now();
        let known = self.known_reading_copies(within, reading_copies).await?;
        if reading_copies
            .iter()
            .any(|reading_copy| !known.contains_key(reading_copy))
        {
            return Err(CommentsError::ReadingCopyUnknown);
        }
        if known
            .values()
            .any(|reading_copy| !reading_copy.is_open_at(now))
        {
            return Err(CommentsError::ReadingCopyClosed);
        }

        Ok(known)
    }

    /// The reading copies asked for whose opening was heard, as the readings told them; one never heard of
    /// or deleted is left out. A caller holding a transaction passes it, so the read sees what it wrote.
    pub(crate) async fn known_reading_copies(
        &self,
        within: Option<&mut Transaction>,
        reading_copies: &[ReadingCopyLink],
    ) -> Result<HashMap<ReadingCopyLink, KnownReadingCopy>, CommentsError> {
        let asked: Vec<&str> = reading_copies.iter().map(ReadingCopyLink::as_str).collect();

        Ok(self
            .reading_copies
            .openings
            .openings_of(within, &asked)
            .await?
            .into_iter()
            .map(|(copy, opening)| (ReadingCopyLink::from(copy), KnownReadingCopy::of(opening)))
            .collect())
    }

    /// The project an open reading copy was made of; a copy not heard of yet, or closed, is refused.
    pub(crate) async fn project_of_open(
        &self,
        reading_copy: &ReadingCopyLink,
    ) -> Result<ProjectLink, CommentsError> {
        self.open_reading_copies(None, std::slice::from_ref(reading_copy))
            .await?
            .remove(reading_copy)
            .map(|known| known.project)
            .ok_or(CommentsError::ReadingCopyUnknown)
    }

    /// Whether the comments have not heard of a reading copy yet, as one just made is heard of a moment later.
    pub(crate) async fn is_not_heard_of_yet(
        &self,
        reading_copy: &ReadingCopyLink,
    ) -> Result<bool, CommentsError> {
        Ok(self
            .known_reading_copies(None, std::slice::from_ref(reading_copy))
            .await?
            .is_empty())
    }

    /// Refuses unless the agent may begin a draft on a reading copy not heard of yet: only an account,
    /// or anyone where the instance keeps no accounts, makes a copy to draft on.
    pub(crate) fn assert_may_draft_pending(&self, agent: &Agent) -> Result<(), CommentsError> {
        if let Agent::Guest(_) | Agent::System = agent {
            return Err(CommentsError::ReadingCopyUnknown);
        }

        Ok(())
    }

    /// Refuses unless the agent may see a piece: a guest without an account as far as they were let in,
    /// anyone who may read its project, and an account that may not as far as it was let in as a guest.
    pub(crate) async fn assert_may_see(
        &self,
        piece: &CataloguedComment,
        agent: &Agent,
    ) -> Result<(), CommentsError> {
        let visible = match agent {
            Agent::Guest(_) => self.visible_to_guest(piece, agent).await?,
            Agent::Account(_) => {
                self.may_read(None, agent, &piece.project).await?
                    || self.visible_to_guest(piece, agent).await?
            }
            Agent::Local | Agent::System => self.may_read(None, agent, &piece.project).await?,
        };
        if !visible {
            return Err(CommentsError::CommentNotThere);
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
    ) -> Result<(), CommentsError> {
        if mentioned.is_empty() {
            return Ok(());
        }
        if self.comes_as_a_guest(agent, project).await? {
            return Err(CommentsError::MentionUnknown);
        }
        let mut besides: Option<Vec<Agent>> = None;
        for who in mentioned {
            let someone = Agent::from(&who);
            if let Mentioned::Account(_) = &who
                && self.may_read(None, &someone, project).await?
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
                return Err(CommentsError::MentionUnknown);
            }
        }

        Ok(())
    }

    /// Refuses once the reading copy a piece lies in is closed, or not heard of; a piece on anything else is always open.
    pub(crate) async fn assert_still_open_for_feedback(
        &self,
        about: &About,
    ) -> Result<(), CommentsError> {
        match comments::reading_copy_of(about) {
            Some(reading_copy) => self
                .open_reading_copies(None, std::slice::from_ref(&reading_copy))
                .await
                .map(|_| ()),
            None => Ok(()),
        }
    }

    /// Refuses a piece about a passage that holds no words, as nothing could be pointed at.
    pub(crate) fn assert_about_something(&self, about: &About) -> Result<(), CommentsError> {
        if !about.holds_something() {
            return Err(CommentsError::PassageEmpty);
        }
        if !about.lies_shallow_enough() {
            return Err(CommentsError::PassageTooDeep);
        }
        if !about.quotes_little_enough() {
            return Err(CommentsError::PassageTooLong);
        }

        Ok(())
    }

    /// Refuses unless the agent may count what is pending where asked: a member who may read it,
    /// as a guest has no work to do on it.
    pub(crate) async fn assert_may_count_pending(
        &self,
        asked: &Asked,
        agent: &Agent,
    ) -> Result<(), CommentsError> {
        if self.readable(asked, agent).await? == ReadAs::Guest {
            return Err(CommentsError::ProjectNotThere);
        }

        Ok(())
    }

    /// Refuses unless the agent may count on every subject: a guest without an account on what they were let in to,
    /// anyone who may read every project the subjects lie in, and an account that may not on what it was let in to.
    pub(crate) async fn assert_may_count_on(
        &self,
        subjects: &[Subject],
        agent: &Agent,
    ) -> Result<(), CommentsError> {
        if let Agent::Guest(_) = agent {
            return self.assert_open_to_guest(subjects, agent).await;
        }

        match self.assert_may_read_the_projects_of(subjects, agent).await {
            Ok(()) => Ok(()),
            Err(CommentsError::ProjectNotThere) => {
                if !matches!(agent, Agent::Account(_)) {
                    return Err(CommentsError::ProjectNotThere);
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
    ) -> Result<(), CommentsError> {
        for project in self.projects_of(None, subjects).await? {
            self.assert_may_read(agent, &project).await?;
        }

        Ok(())
    }
}
