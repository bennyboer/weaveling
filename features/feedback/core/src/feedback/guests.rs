use eventsourcing::Agent;

use crate::about::Subject;
use crate::catalog::CataloguedFeedback;
use crate::error::FeedbackError;
use crate::feedback;
use crate::feedback::{Asked, FeedbackCore};
use crate::link::{ProjectLink, ReadingCopyLink};

impl FeedbackCore {
    /// Refuses unless a guest asks of the subjects they were let in to, or of the threads of their own pieces there, alone;
    /// anything else is not there for them.
    pub(crate) async fn assert_asked_of_the_subject_joined(
        &self,
        asked: &Asked,
        guest: &Agent,
    ) -> Result<(), FeedbackError> {
        let (None, Some(subjects)) = (&asked.project, &asked.subjects) else {
            return Err(FeedbackError::ProjectNotThere);
        };
        if subjects.is_empty() {
            return Err(FeedbackError::ProjectNotThere);
        }

        self.assert_open_to_guest(subjects, guest).await
    }

    /// Whether a guest may look on a subject: a copy they were let in to, or the thread of a piece of theirs there.
    pub(crate) async fn open_to_guest(
        &self,
        subject: &Subject,
        guest: &Agent,
    ) -> Result<bool, FeedbackError> {
        match subject {
            Subject::Feedback(root) => match self.feedback.piece(root).await? {
                Some(root) => self.own_on_the_subject_joined(&root, guest).await,
                None => Ok(false),
            },
            Subject::ReadingCopy(copy) => self.let_in_to(guest, copy).await,
        }
    }

    /// Whether the agent comes to a project as a guest: someone without an account always,
    /// an account where it may not read the project.
    pub(crate) async fn comes_as_a_guest(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<bool, FeedbackError> {
        match agent {
            Agent::Guest(_) => Ok(true),
            Agent::Account(_) => self.may_not_read(agent, project).await,
            Agent::Local | Agent::System => Ok(false),
        }
    }

    /// Whether a guest was let in to a reading copy, as the guests told it.
    pub(crate) async fn let_in_to(
        &self,
        guest: &Agent,
        copy: &ReadingCopyLink,
    ) -> Result<bool, FeedbackError> {
        Ok(self
            .guest_access
            .lets_in(guest, &feedback::letting_in::as_subject(copy))
            .await?)
    }

    /// Whether a piece is a guest's own, given on a copy they were let in to.
    pub(crate) async fn own_on_the_subject_joined(
        &self,
        piece: &CataloguedFeedback,
        guest: &Agent,
    ) -> Result<bool, FeedbackError> {
        if &piece.written_by != guest {
            return Ok(false);
        }

        match feedback::reading_copy_of(&piece.about) {
            Some(copy) => self.let_in_to(guest, &copy).await,
            None => Ok(false),
        }
    }

    /// Whether a piece is visible to a guest: their own on a copy they were let in to, or a reply in the thread of one,
    /// whoever wrote it.
    pub(crate) async fn visible_to_guest(
        &self,
        piece: &CataloguedFeedback,
        guest: &Agent,
    ) -> Result<bool, FeedbackError> {
        match piece.about.replying_to() {
            Some(root) => self.open_to_guest(&Subject::Feedback(*root), guest).await,
            None => self.own_on_the_subject_joined(piece, guest).await,
        }
    }

    /// Refuses unless every subject is open to the agent as a guest.
    pub(crate) async fn assert_open_to_guest(
        &self,
        subjects: &[Subject],
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        for subject in subjects {
            if !self.open_to_guest(subject, agent).await? {
                return Err(FeedbackError::ProjectNotThere);
            }
        }

        Ok(())
    }
}
