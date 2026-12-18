use authorizing::Act;
use eventsourcing::{Agent, AggregateId};
use transacting::Transaction;

use crate::about::{About, Subject};
use crate::catalog::CataloguedFeedback;
use crate::comment::{Comment, CommentBlock};
use crate::error::FeedbackError;
use crate::feedback;
use crate::feedback::{COUNTED_AT_ONCE, FeedbackCore, ListedFeedback};
use crate::id::FeedbackId;
use crate::link::ReadingCopyLink;
use crate::piece::{Deleter, FeedbackCommand, FeedbackKind};

impl FeedbackCore {
    /// A piece as its events leave it within a transaction, as a change answers with it; none once it is deleted.
    pub(crate) async fn as_it_stands(
        &self,
        transaction: &mut Transaction,
        piece: FeedbackId,
    ) -> Result<Option<CataloguedFeedback>, FeedbackError> {
        let standing = self
            .events
            .latest_within(transaction, &AggregateId::from(&piece))
            .await?;

        Ok(CataloguedFeedback::of(piece, &standing.state).filter(|_| !standing.state.is_deleted()))
    }

    /// The agent's own drafts among the pieces named, oldest first; any other piece named is passed over.
    pub(crate) async fn own_drafts(
        &self,
        named: &[String],
        agent: &Agent,
    ) -> Result<Vec<CataloguedFeedback>, FeedbackError> {
        let mut drafts = Vec::new();
        for piece in named {
            match self.found(piece, agent).await {
                Ok(found) => {
                    if found.is_draft() {
                        drafts.push(found);
                    }
                }
                Err(FeedbackError::FeedbackNotThere) => {}
                Err(failure) => return Err(failure),
            }
        }
        drafts.sort_by_key(|draft| (draft.written_at, draft.id));
        drafts.dedup_by_key(|draft| draft.id);

        Ok(drafts)
    }

    /// The piece given a reply goes to, as the replier finds it: the piece named,
    /// or, where that is a reply, the piece its thread began with. A draft is not there, as nobody replies to it.
    pub(crate) async fn thread_root(
        &self,
        to: &str,
        agent: &Agent,
    ) -> Result<CataloguedFeedback, FeedbackError> {
        let named = self.found(to, agent).await?;
        let root = match named.about.replying_to() {
            Some(root) => self.found(&root.to_string(), agent).await?,
            None => named,
        };
        if root.is_draft() {
            return Err(FeedbackError::FeedbackNotThere);
        }

        Ok(root)
    }

    /// Carries out a command on a piece, answering with it as it then stands; the catalog follows from its events.
    pub(crate) async fn carried_out(
        &self,
        piece: FeedbackId,
        command: FeedbackCommand,
        agent: &Agent,
    ) -> Result<Option<CataloguedFeedback>, FeedbackError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            self.events
                .execute(
                    transaction,
                    &AggregateId::from(&piece),
                    command.clone(),
                    agent,
                )
                .await?;

            self.as_it_stands(transaction, piece).await
        })
    }

    /// Submits the drafts named together, so everyone who may see their subject's feedback sees them:
    /// those the client shows, so one saved a moment before is not left out.
    /// Only the agent's own drafts are submitted; a piece submitted already, deleted, or someone else's is passed over.
    /// It answers with what was submitted, oldest first. Drafts on a copy closed by now are refused, all of them together.
    pub async fn submit(
        &self,
        named: &[String],
        agent: &Agent,
    ) -> Result<Vec<ListedFeedback>, FeedbackError> {
        if named.len() > COUNTED_AT_ONCE {
            return Err(FeedbackError::TooManyCounted);
        }
        let drafts = self.own_drafts(named, agent).await?;
        let mut copies: Vec<ReadingCopyLink> = drafts
            .iter()
            .filter_map(|draft| feedback::reading_copy_of(&draft.about))
            .collect();
        copies.sort();
        copies.dedup();
        self.open_reading_copies(&copies).await?;
        let mut mentioned_as_guests = Vec::new();
        for draft in &drafts {
            mentioned_as_guests.push(
                self.mentioned_as_guests(
                    &draft.mentioned(),
                    &draft.project,
                    &draft.about.subject(),
                )
                .await?,
            );
        }

        let submissions = self.submissions_of(&drafts, agent).await?;

        let submitted = transacting::retrying!(&*self.transactions, |transaction| {
            let mut submitted = Vec::new();
            for (draft, mentioned_as_guests) in drafts.iter().zip(&mentioned_as_guests) {
                let Some(submission) = submissions.get(&draft.about.subject()) else {
                    continue;
                };
                self.events
                    .execute(
                        transaction,
                        &AggregateId::from(&draft.id),
                        FeedbackCommand::Submit {
                            mentioned_as_guests: mentioned_as_guests.clone(),
                            submission: submission.clone(),
                        },
                        agent,
                    )
                    .await?;
                submitted.extend(self.as_it_stands(transaction, draft.id).await?);
            }

            Ok::<_, FeedbackError>(submitted)
        })?;

        self.listed(submitted).await
    }

    /// Starts a draft of a comment or a remark about something, which only whoever writes it sees until they submit it,
    /// on a reading copy while it is open. A remark is left only by the authors and owners of the copy's project.
    pub async fn draft(
        &self,
        about: About,
        kind: FeedbackKind,
        comment: Vec<CommentBlock>,
        agent: &Agent,
    ) -> Result<ListedFeedback, FeedbackError> {
        let comment = Comment::new(comment)?;
        if !about.holds_something() {
            return Err(FeedbackError::PassageEmpty);
        }
        let copy = feedback::reading_copy_of(&about).ok_or(FeedbackError::RepliesSentAtOnce)?;
        let known = self
            .open_reading_copies(std::slice::from_ref(&copy))
            .await?;
        let project = known
            .get(&copy)
            .map(|copy| copy.project.clone())
            .ok_or(FeedbackError::ReadingCopyUnknown)?;
        self.assert_may_give_on(agent, &copy, &project).await?;
        if kind == FeedbackKind::Remark {
            self.assert_may_remark_in(agent, &project).await?;
        }
        self.assert_mentioning_only_the_mentionable(
            agent,
            comment.mentioned(),
            &project,
            &Subject::ReadingCopy(copy.clone()),
        )
        .await?;
        let piece = FeedbackId::generate(self.clock.now());

        let drafted = transacting::retrying!(&*self.transactions, |transaction| {
            self.events
                .begin(
                    transaction,
                    &AggregateId::from(&piece),
                    FeedbackCommand::Draft {
                        project: project.clone(),
                        about: about.clone(),
                        kind,
                        comment: comment.clone(),
                    },
                    agent,
                )
                .await?;

            self.as_it_stands(transaction, piece).await
        })?;

        self.listed_one(drafted.ok_or(FeedbackError::FeedbackNotThere)?)
            .await
    }

    /// Replies on a piece given, sent at once, by whoever may read its project, while the copy it was given in is open.
    /// A reply to a reply is one to the piece that began the thread, as threads on a reading copy are flat.
    pub async fn reply(
        &self,
        to: &str,
        comment: Vec<CommentBlock>,
        agent: &Agent,
    ) -> Result<ListedFeedback, FeedbackError> {
        let comment = Comment::new(comment)?;
        let root = self.thread_root(to, agent).await?;
        self.still_open_for_feedback(&root.about).await?;
        let on = Subject::Feedback(root.id);
        self.assert_mentioning_only_the_mentionable(agent, comment.mentioned(), &root.project, &on)
            .await?;
        let mentioned_as_guests = self
            .mentioned_as_guests(&comment.mentioned(), &root.project, &on)
            .await?;
        let submission = self
            .reply_submission(&on, &root.project, &comment.mentioned(), agent)
            .await?;
        let piece = FeedbackId::generate(self.clock.now());

        let replied = transacting::retrying!(&*self.transactions, |transaction| {
            self.events
                .begin(
                    transaction,
                    &AggregateId::from(&piece),
                    FeedbackCommand::Reply {
                        project: root.project.clone(),
                        to: root.id,
                        comment: comment.clone(),
                        mentioned_as_guests: mentioned_as_guests.clone(),
                        thread_passage: root.about.passage().map(str::to_owned),
                        submission: submission.clone(),
                    },
                    agent,
                )
                .await?;

            self.as_it_stands(transaction, piece).await
        })?;

        self.listed_one(replied.ok_or(FeedbackError::FeedbackNotThere)?)
            .await
    }

    /// Rewrites what a piece of feedback says, for whoever wrote it; once submitted, it is marked edited.
    pub async fn rewrite(
        &self,
        feedback: &str,
        comment: Vec<CommentBlock>,
        agent: &Agent,
    ) -> Result<ListedFeedback, FeedbackError> {
        let comment = Comment::new(comment)?;
        let piece = self.found(feedback, agent).await?;
        let before = piece.comment.as_ref().ok_or(FeedbackError::NotYours)?;
        let newly = comment.newly_mentioned(before);
        let on = piece.about.subject();
        self.assert_mentioning_only_the_mentionable(agent, newly.clone(), &piece.project, &on)
            .await?;
        let mentioned_as_guests = self
            .mentioned_as_guests(&newly, &piece.project, &on)
            .await?;
        let thread_passage = match piece.about.replying_to() {
            Some(_) => self
                .thread_root(feedback, agent)
                .await?
                .about
                .passage()
                .map(str::to_owned),
            None => None,
        };
        let rewritten = self
            .carried_out(
                piece.id,
                FeedbackCommand::Reword {
                    comment,
                    mentioned_as_guests,
                    thread_passage,
                },
                agent,
            )
            .await?;

        self.listed_one(rewritten.ok_or(FeedbackError::FeedbackNotThere)?)
            .await
    }

    /// Marks a piece of feedback submitted as done, or not done again.
    /// A draft is not there for this: only feedback given is worked through.
    pub async fn mark_done(
        &self,
        feedback: &str,
        done: bool,
        agent: &Agent,
    ) -> Result<ListedFeedback, FeedbackError> {
        let piece = self.found(feedback, agent).await?;
        self.allowed(
            agent,
            Act::Write,
            &piece.project,
            FeedbackError::MarkedByAuthorsAlone,
        )
        .await?;
        let command = if done {
            FeedbackCommand::MarkDone
        } else {
            FeedbackCommand::MarkNotDone
        };
        let marked = self.carried_out(piece.id, command, agent).await?;

        self.listed_one(marked.ok_or(FeedbackError::FeedbackNotThere)?)
            .await
    }

    /// Deletes a piece of feedback, for whoever wrote it, or for an owner of its project once it is given; its words are erased.
    pub async fn delete(&self, feedback: &str, agent: &Agent) -> Result<(), FeedbackError> {
        let piece = self.found(feedback, agent).await?;
        let deleter = if &piece.written_by == agent {
            Deleter::Writer
        } else {
            self.allowed(agent, Act::Manage, &piece.project, FeedbackError::NotYours)
                .await?;
            Deleter::Owner
        };
        self.erase(piece.id, deleter, agent).await
    }
}
