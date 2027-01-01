use std::collections::HashMap;

use eventsourcing::Agent;

use crate::about::Subject;
use crate::catalog::CataloguedComment;
use crate::comments;
use crate::comments::{Asked, CommentsCore, ListedComment, Page};
use crate::error::CommentsError;
use crate::id::CommentId;
use crate::link::{ProjectLink, ReadingCopyLink};
use crate::piece::Visibility;

impl CommentsCore {
    /// Refuses unless a guest asks of the subjects they were let in to, or of the threads of their own pieces there, alone;
    /// anything else is not there for them.
    pub(crate) async fn assert_asked_of_the_subject_joined(
        &self,
        asked: &Asked,
        guest: &Agent,
    ) -> Result<(), CommentsError> {
        let (None, Some(subjects)) = (&asked.project, &asked.subjects) else {
            return Err(CommentsError::ProjectNotThere);
        };
        if subjects.is_empty() {
            return Err(CommentsError::ProjectNotThere);
        }

        self.assert_open_to_guest(subjects, guest).await
    }

    /// Whether a guest may look on a subject: a copy they were let in to, or there the thread of a piece of theirs
    /// or of a comment for the readers the authors left.
    pub(crate) async fn open_to_guest(
        &self,
        subject: &Subject,
        guest: &Agent,
    ) -> Result<bool, CommentsError> {
        match subject {
            Subject::Comment(root) => match self.comments.piece(None, root).await? {
                Some(root) => Ok(self.own_on_the_subject_joined(&root, guest).await?
                    || self
                        .comment_for_the_readers_on_the_subject_joined(&root, guest)
                        .await?),
                None => Ok(false),
            },
            Subject::ReadingCopy(copy) => self.let_in_while_open(guest, copy).await,
            Subject::LiveWork(_) => Ok(false),
        }
    }

    /// Whether a piece is a comment for the readers the authors gave on a copy the guest was let in to, which every reader of it sees.
    pub(crate) async fn comment_for_the_readers_on_the_subject_joined(
        &self,
        piece: &CataloguedComment,
        guest: &Agent,
    ) -> Result<bool, CommentsError> {
        if piece.visibility != Visibility::Readers || piece.is_draft() {
            return Ok(false);
        }

        match comments::reading_copy_of(&piece.about) {
            Some(copy) => self.let_in_while_open(guest, &copy).await,
            None => Ok(false),
        }
    }

    /// The replies a guest sees in the threads of comments for the readers, by each of them, all of them read together:
    /// their own, and those that name them. Those of the other readers stay theirs and the authors',
    /// so guests never see each other. A comment for the readers nobody replied to them on is left out.
    pub(crate) async fn replies_seen_by_guest(
        &self,
        roots: Vec<CommentId>,
        guest: &Agent,
    ) -> Result<HashMap<CommentId, usize>, CommentsError> {
        if roots.is_empty() {
            return Ok(HashMap::new());
        }
        let threads = Asked {
            subjects: Some(roots.into_iter().map(Subject::Comment).collect()),
            ..Asked::default()
        };
        let mut seen: HashMap<CommentId, usize> = HashMap::new();
        for reply in self
            .comments
            .submitted(&threads, None, &Page::default())
            .await?
        {
            if let Some(root) = reply.about.replying_to()
                && for_guest_in_a_thread_for_the_readers(&reply, guest)
            {
                *seen.entry(*root).or_default() += 1;
            }
        }

        Ok(seen)
    }

    /// The pieces listed for a guest, each comment for the readers counting only the replies they see in its thread.
    pub(crate) async fn as_a_guest_sees_them(
        &self,
        mut listed: Vec<ListedComment>,
        guest: &Agent,
    ) -> Result<Vec<ListedComment>, CommentsError> {
        let for_the_readers: Vec<CommentId> = listed
            .iter()
            .filter(|piece| piece.visibility == Visibility::Readers && !piece.is_draft())
            .map(|piece| piece.id)
            .collect();
        let seen = self.replies_seen_by_guest(for_the_readers, guest).await?;
        for piece in &mut listed {
            if piece.visibility == Visibility::Readers && !piece.is_draft() {
                piece.replies = seen.get(&piece.id).copied().unwrap_or(0);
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
    ) -> Result<bool, CommentsError> {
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
    ) -> Result<bool, CommentsError> {
        let known = self
            .known_reading_copies(None, std::slice::from_ref(copy))
            .await?;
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
    ) -> Result<bool, CommentsError> {
        Ok(self
            .guest_access
            .lets_in(None, guest, &comments::letting_in::as_subject(copy))
            .await?)
    }

    /// Whether a piece is a guest's own, given on a copy they were let in to.
    pub(crate) async fn own_on_the_subject_joined(
        &self,
        piece: &CataloguedComment,
        guest: &Agent,
    ) -> Result<bool, CommentsError> {
        if &piece.written_by != guest {
            return Ok(false);
        }

        match comments::reading_copy_of(&piece.about) {
            Some(copy) => self.let_in_while_open(guest, &copy).await,
            None => Ok(false),
        }
    }

    /// Whether a piece is visible to a guest: their own on a copy they were let in to, or a reply in the thread of one,
    /// whoever wrote it; a comment for the readers the authors left there, and in its thread their own replies and those that name them.
    pub(crate) async fn visible_to_guest(
        &self,
        piece: &CataloguedComment,
        guest: &Agent,
    ) -> Result<bool, CommentsError> {
        match piece.about.replying_to() {
            Some(root) => {
                let Some(root) = self.comments.piece(None, root).await? else {
                    return Ok(false);
                };
                if self.own_on_the_subject_joined(&root, guest).await? {
                    return Ok(true);
                }

                Ok(self
                    .comment_for_the_readers_on_the_subject_joined(&root, guest)
                    .await?
                    && for_guest_in_a_thread_for_the_readers(piece, guest))
            }
            None => Ok(self.own_on_the_subject_joined(piece, guest).await?
                || self
                    .comment_for_the_readers_on_the_subject_joined(piece, guest)
                    .await?),
        }
    }

    /// Refuses unless every subject is open to the agent as a guest.
    pub(crate) async fn assert_open_to_guest(
        &self,
        subjects: &[Subject],
        agent: &Agent,
    ) -> Result<(), CommentsError> {
        for subject in subjects {
            if !self.open_to_guest(subject, agent).await? {
                return Err(CommentsError::ProjectNotThere);
            }
        }

        Ok(())
    }
}

/// Whether a reply in the thread of a comment for the readers is for the guest: their own, or one naming them.
fn for_guest_in_a_thread_for_the_readers(reply: &CataloguedComment, guest: &Agent) -> bool {
    &reply.written_by == guest
        || reply
            .mentioned()
            .iter()
            .any(|who| &Agent::from(who) == guest)
}
