use std::error::Error;
use std::sync::Arc;

use async_trait::async_trait;
use comments_contract::GivenCommentChangeDTO;
use comments_core::CommentsCore;
use eventsourcing::Agent;
use live::{About, Broadcaster, Gate, Refused, Sieve, Subscribed, Topic};
use live_contract::FrameDTO;

use crate::{GivenCommentChanges, ReadersGate};

/// The comments given in a project, followed under `comments`, about `{ project }`, by whoever may read it.
/// Each follower hears only of the comments they may find: someone else's comment for themselves alone is held back.
/// A comment gone passes to everyone, so a comment narrowed to its writer alone leaves the others' screens.
pub struct CommentsTopic {
    comments: CommentsCore,
    broadcaster: Broadcaster<GivenCommentChanges>,
}

impl CommentsTopic {
    pub fn new(comments: CommentsCore, broadcaster: Broadcaster<GivenCommentChanges>) -> Self {
        Self {
            comments,
            broadcaster,
        }
    }
}

#[async_trait]
impl Topic for CommentsTopic {
    fn named(&self) -> &'static str {
        "comments"
    }

    async fn subscribe(&self, agent: &Agent, about: &About) -> Result<Subscribed, Refused> {
        let Some(channel) = crate::given_comments_changes_of(about) else {
            return Err(Refused::NotThere);
        };
        let gate: Arc<dyn Gate> = Arc::new(ReadersGate(self.comments.clone()));
        let admission = live::admitted(gate, agent, &channel.to_string()).await?;

        Ok(Subscribed::hearing(self.broadcaster.hear(channel))
            .while_admitted(admission)
            .sifted(Arc::new(HeardOfBy {
                agent: agent.clone(),
                comments: self.comments.clone(),
            })))
    }
}

struct HeardOfBy {
    agent: Agent,
    comments: CommentsCore,
}

#[async_trait]
impl Sieve for HeardOfBy {
    async fn lets_through(&self, frame: &FrameDTO) -> Result<bool, Box<dyn Error + Send + Sync>> {
        let Some(comment) = frame.of.as_deref() else {
            return Ok(false);
        };
        if let Ok(GivenCommentChangeDTO::Gone { .. }) =
            serde_json::from_value::<GivenCommentChangeDTO>(frame.event.clone())
        {
            return Ok(true);
        }

        Ok(self.comments.may_hear_of(comment, &self.agent).await?)
    }
}
