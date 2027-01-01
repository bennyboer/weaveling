use eventsourcing::Agent;

use crate::about::Subject;
use crate::catalog::CataloguedComment;
use crate::comments::giving::REPLIES_PER_COMMENT;
use crate::comments::{CommentsCore, ListedComment};
use crate::error::CommentsError;
use crate::piece::{CommentCommand, Visibility};

impl CommentsCore {
    /// Changes who sees a comment, for whoever wrote it, either way, until anyone else replied to it.
    /// The readers are chosen only by whoever may write for them, only me only by a member.
    /// Its writer's own replies follow it, and widening what only its writer saw tells whoever it mentions, as if it were new.
    pub async fn change_visibility(
        &self,
        comment: &str,
        to: Visibility,
        agent: &Agent,
    ) -> Result<ListedComment, CommentsError> {
        let piece = self.found(comment, agent).await?;
        if &piece.written_by != agent {
            return Err(CommentsError::NotYours);
        }
        if piece.about.replying_to().is_some() {
            return Err(CommentsError::ReplyFollowsItsThread);
        }
        match to {
            Visibility::Readers => {
                self.assert_may_write_for_the_readers_in(agent, &piece.project)
                    .await?;
            }
            Visibility::Private => {
                self.assert_may_write_for_themselves_in(agent, &piece.project)
                    .await?;
            }
            Visibility::Members => {}
        }
        self.assert_not_replied_to_by_others(&piece).await?;
        let on = Subject::Comment(piece.id);
        let replies = self
            .comments
            .pieces(
                &self
                    .comments
                    .pieces_on(&on, None, REPLIES_PER_COMMENT.most())
                    .await?,
            )
            .await?;
        let mut changes = vec![(
            piece.id,
            CommentCommand::ChangeVisibility {
                to,
                as_its_thread: false,
                mentioned_as_guests: self
                    .mentioned_as_guests(&piece.mentioned(), &piece.project, &piece.about.subject())
                    .await?,
                thread_passage: None,
            },
        )];
        for reply in &replies {
            changes.push((
                reply.id,
                CommentCommand::ChangeVisibility {
                    to: crate::comments::seeing::of_a_reply_to(to),
                    as_its_thread: true,
                    mentioned_as_guests: self
                        .mentioned_as_guests(&reply.mentioned(), &piece.project, &on)
                        .await?,
                    thread_passage: piece.about.passage().map(str::to_owned),
                },
            ));
        }

        let changed = transactions::retrying!(&*self.transactions, |transaction| {
            let mut changed = None;
            for (id, command) in &changes {
                let done = self
                    .service
                    .carry_out(transaction, *id, command.clone(), agent)
                    .await?;
                if *id == piece.id {
                    changed = done;
                }
            }

            Ok::<_, CommentsError>(changed)
        })?;

        self.listed_one(changed.ok_or(CommentsError::CommentNotThere)?)
            .await
    }

    /// Refuses once anyone but its writer replied to a comment, as narrowing it then would hide what they wrote.
    async fn assert_not_replied_to_by_others(
        &self,
        piece: &CataloguedComment,
    ) -> Result<(), CommentsError> {
        let repliers = self.comments.givers_on(&Subject::Comment(piece.id)).await?;
        match repliers.iter().any(|replier| replier != &piece.written_by) {
            true => Err(CommentsError::RepliedToByOthers),
            false => Ok(()),
        }
    }
}

/// Who sees a reply in the thread of a comment seen so: its writer alone where only they see the comment, else the members.
pub(crate) fn of_a_reply_to(root: Visibility) -> Visibility {
    match root {
        Visibility::Private => Visibility::Private,
        Visibility::Members | Visibility::Readers => Visibility::Members,
    }
}
