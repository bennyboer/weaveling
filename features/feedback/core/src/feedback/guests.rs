use eventsourcing::Agent;

use crate::about::Subject;
use crate::catalog::CataloguedFeedback;
use crate::error::FeedbackError;
use crate::feedback;
use crate::feedback::{Asked, FeedbackCore, ListedFeedback, Page};
use crate::id::FeedbackId;
use crate::link::{ProjectLink, ReadingCopyLink};
use crate::piece::FeedbackKind;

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

    /// Whether a guest may look on a subject: a copy they were let in to, or there the thread of a piece of theirs
    /// or of a remark the authors left.
    pub(crate) async fn open_to_guest(
        &self,
        subject: &Subject,
        guest: &Agent,
    ) -> Result<bool, FeedbackError> {
        match subject {
            Subject::Feedback(root) => match self.feedback.piece(root).await? {
                Some(root) => Ok(self.own_on_the_subject_joined(&root, guest).await?
                    || self.remark_on_the_subject_joined(&root, guest).await?),
                None => Ok(false),
            },
            Subject::ReadingCopy(copy) => self.let_in_while_open(guest, copy).await,
        }
    }

    /// Whether a piece is a remark the authors gave on a copy the guest was let in to, which every reader of it sees.
    pub(crate) async fn remark_on_the_subject_joined(
        &self,
        piece: &CataloguedFeedback,
        guest: &Agent,
    ) -> Result<bool, FeedbackError> {
        if piece.kind != FeedbackKind::Remark || piece.is_draft() {
            return Ok(false);
        }

        match feedback::reading_copy_of(&piece.about) {
            Some(copy) => self.let_in_while_open(guest, &copy).await,
            None => Ok(false),
        }
    }

    /// The replies in a remark's thread a guest sees: their own, and those that name them.
    /// Those of the other readers stay theirs and the authors', so guests never see each other.
    pub(crate) async fn replies_seen_by_guest(
        &self,
        root: &FeedbackId,
        guest: &Agent,
    ) -> Result<usize, FeedbackError> {
        let thread = Asked {
            subjects: Some(vec![Subject::Feedback(*root)]),
            ..Asked::default()
        };

        Ok(self
            .feedback
            .submitted(&thread, None, &Page::default())
            .await?
            .iter()
            .filter(|reply| for_guest_in_a_remark_thread(reply, guest))
            .count())
    }

    /// The pieces listed for a guest, each remark counting only the replies they see in its thread.
    pub(crate) async fn as_a_guest_sees_them(
        &self,
        mut listed: Vec<ListedFeedback>,
        guest: &Agent,
    ) -> Result<Vec<ListedFeedback>, FeedbackError> {
        for piece in &mut listed {
            if piece.kind == FeedbackKind::Remark && !piece.is_draft() {
                piece.replies = self.replies_seen_by_guest(&piece.id, guest).await?;
            }
        }

        Ok(listed)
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

    /// Whether a guest was let in to a reading copy and may still read it:
    /// once the copy closes, or while its project lies in the trash, nobody who came by a link reads it.
    pub(crate) async fn let_in_while_open(
        &self,
        guest: &Agent,
        copy: &ReadingCopyLink,
    ) -> Result<bool, FeedbackError> {
        let known = self.copies.known(std::slice::from_ref(copy)).await?;
        let Some(known) = known.get(copy) else {
            return Ok(false);
        };
        if !known.is_open_at(self.clock.now())
            || self
                .access
                .lies_in_the_trash(known.project.as_str())
                .await?
        {
            return Ok(false);
        }

        self.let_in_to(guest, copy).await
    }

    /// Whether a guest was let in to a reading copy, as the guests told it, whether or not it is still open.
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
            Some(copy) => self.let_in_while_open(guest, &copy).await,
            None => Ok(false),
        }
    }

    /// Whether a piece is visible to a guest: their own on a copy they were let in to, or a reply in the thread of one,
    /// whoever wrote it; a remark the authors left there, and in its thread their own replies and those that name them.
    pub(crate) async fn visible_to_guest(
        &self,
        piece: &CataloguedFeedback,
        guest: &Agent,
    ) -> Result<bool, FeedbackError> {
        match piece.about.replying_to() {
            Some(root) => match self.feedback.piece(root).await? {
                Some(root) if self.own_on_the_subject_joined(&root, guest).await? => Ok(true),
                Some(root) if self.remark_on_the_subject_joined(&root, guest).await? => {
                    Ok(for_guest_in_a_remark_thread(piece, guest))
                }
                _ => Ok(false),
            },
            None => Ok(self.own_on_the_subject_joined(piece, guest).await?
                || self.remark_on_the_subject_joined(piece, guest).await?),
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

/// Whether a reply in a remark's thread is for the guest: their own, or one naming them.
fn for_guest_in_a_remark_thread(reply: &CataloguedFeedback, guest: &Agent) -> bool {
    &reply.written_by == guest
        || reply
            .mentioned()
            .iter()
            .any(|who| &Agent::from(who) == guest)
}
