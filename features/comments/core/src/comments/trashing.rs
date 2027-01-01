use std::error::Error;

use async_trait::async_trait;
use authorizing::Act;
use eventsourcing::Agent;
use trash_keeping::{KEPT_IN_THE_TRASH_FOR, Purge, Trashed};

use crate::about::Subject;
use crate::catalog::CataloguedComment;
use crate::comments::CommentsCore;
use crate::error::CommentsError;
use crate::id::CommentId;
use crate::piece::{CommentCommand, Deleter, KIND};

impl CommentsCore {
    /// Deletes a comment, for whoever wrote it, or for an owner of its project once it is given.
    /// A comment a member gave goes into the project's trash, with the replies on it waiting there too,
    /// from where it can be restored for a while. A draft, and what a guest deletes, is deleted for good, its words erased,
    /// as a guest has no trash to restore it from.
    pub async fn delete(&self, comment: &str, agent: &Agent) -> Result<(), CommentsError> {
        let piece = self.found(comment, agent).await?;
        if piece.in_the_trash {
            return Err(CommentsError::CommentNotThere);
        }
        let deleter = self.deleter_of(&piece, agent).await?;
        if piece.is_draft() || matches!(agent, Agent::Guest(_)) {
            return self.erase(piece.id, deleter, agent).await;
        }

        self.put_into_the_trash(&piece, deleter, agent).await
    }

    /// Takes a comment out of the trash, back where it was, with the replies that waited on it.
    /// Whoever could delete it may: its writer, or an owner of its project, unless it was for its writer alone.
    pub async fn restore(&self, comment: &str, agent: &Agent) -> Result<(), CommentsError> {
        let (piece, _) = self.in_the_trash(comment, agent).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .carry_out(transaction, piece.id, CommentCommand::Restore, agent)
                .await?;
            self.trash
                .take_out(transaction, KIND.as_str(), &piece.id.to_string())
                .await?;

            Ok::<_, CommentsError>(())
        })
    }

    /// Deletes a comment in the trash for good, before its time there is over, with the replies on it.
    pub async fn purge_now(&self, comment: &str, agent: &Agent) -> Result<(), CommentsError> {
        let (piece, deleter) = self.in_the_trash(comment, agent).await?;
        self.erase(piece.id, deleter, agent).await?;

        self.taken_out_of_the_trash(&piece.id).await
    }

    /// Deletes a comment for good once its time in the trash is over, with the replies on it, and takes it out of the trash.
    /// A comment deleted meanwhile, with its reading copy or by its writer leaving, or restored, counts as done.
    /// A comment put into the trash again since it fell due is left there, until its new time is over.
    pub async fn purge(&self, comment: &str) -> Result<(), CommentsError> {
        let id: CommentId = comment
            .parse()
            .map_err(|_| CommentsError::CommentNotThere)?;
        let now = self.clock.now();
        let standing = self.service.latest_if_any(None, &id).await?;
        let until = standing
            .as_ref()
            .filter(|standing| !standing.state.is_deleted())
            .and_then(|standing| standing.state.trashed_until());
        if until.is_some_and(|until| until > now) {
            return Ok(());
        }
        if until.is_some() {
            self.erase(id, Deleter::System, &Agent::System).await?;
        }

        self.taken_out_of_the_trash(&id).await
    }

    /// Who deletes a piece: its writer, or else an owner of its project.
    async fn deleter_of(
        &self,
        piece: &CataloguedComment,
        agent: &Agent,
    ) -> Result<Deleter, CommentsError> {
        if &piece.written_by == agent {
            return Ok(Deleter::Writer);
        }
        self.assert_may(agent, Act::Manage, &piece.project, CommentsError::NotYours)
            .await?;

        Ok(Deleter::Owner)
    }

    /// A piece in the trash the agent finds, and who they are to it. One for its writer alone only its writer finds.
    async fn in_the_trash(
        &self,
        comment: &str,
        agent: &Agent,
    ) -> Result<(CataloguedComment, Deleter), CommentsError> {
        let piece = self.found(comment, agent).await?;
        if !piece.in_the_trash {
            return Err(CommentsError::CommentNotThere);
        }
        let deleter = self.deleter_of(&piece, agent).await?;

        Ok((piece, deleter))
    }

    async fn put_into_the_trash(
        &self,
        piece: &CataloguedComment,
        by: Deleter,
        agent: &Agent,
    ) -> Result<(), CommentsError> {
        let replies = self.replies_on(piece.id).await?;
        let until = self.clock.now() + KEPT_IN_THE_TRASH_FOR;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .carry_out(
                    transaction,
                    piece.id,
                    CommentCommand::Trash { until, by, replies },
                    agent,
                )
                .await?;
            self.trash
                .put_into(transaction, KIND.as_str(), &piece.id.to_string(), until)
                .await?;

            Ok::<_, CommentsError>(())
        })
    }

    /// How many replies were given on a piece, whoever may see them.
    async fn replies_on(&self, piece: CommentId) -> Result<u32, CommentsError> {
        let counted = self
            .comments
            .counted_on(&[Subject::Comment(piece)], &Agent::System)
            .await?;
        let submitted = counted.first().map_or(0, |counted| counted.submitted);

        Ok(u32::try_from(submitted).unwrap_or(u32::MAX))
    }

    async fn taken_out_of_the_trash(&self, piece: &CommentId) -> Result<(), CommentsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.trash
                .take_out(transaction, KIND.as_str(), &piece.to_string())
                .await?;

            Ok::<_, CommentsError>(())
        })
    }
}

#[async_trait]
impl Purge for CommentsCore {
    async fn purge_due(&self, trashed: &Trashed) -> Result<(), Box<dyn Error + Send + Sync>> {
        if trashed.kind != KIND.as_str() {
            return Err(format!("comments keep no {} in their trash", trashed.kind).into());
        }

        Ok(self.purge(&trashed.id).await?)
    }
}
