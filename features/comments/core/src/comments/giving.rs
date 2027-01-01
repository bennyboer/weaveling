use authorizing::Act;
use eventsourcing::Agent;
use limits::{Admission, Limit, RateLimit};

use crate::about::{About, Subject};
use crate::catalog::CataloguedComment;
use crate::comment::{CommentBlock, CommentText};
use crate::comments;
use crate::comments::Counted;
use crate::comments::{CommentsCore, ListedComment, limit};
use crate::error::CommentsError;
use crate::id::CommentId;
use crate::link::{ProjectLink, ReadingCopyLink};
use crate::piece::{CommentCommand, Visibility};

/// How many drafts and replies one account or guest may begin in each stretch of time, unless
/// the operator says otherwise, so that someone let in cannot flood a project with comments.
/// Submitting is not counted, as it gives only what was drafted.
pub const COMMENTING_ALLOWED: RateLimit = RateLimit::hourly(300);

/// What the comments given are counted under, for each account or guest and stretch of time.
pub(crate) const GIVING: &str = "giving-comments";

/// The comments submitted on one reading copy.
pub const COMMENTS_PER_READING_COPY: Limit = Limit::of("comments on one reading copy", 10_000);

/// The replies to one comment.
pub const REPLIES_PER_COMMENT: Limit = Limit::of("replies to one comment", 500);

/// The comments kept on one project's live work.
pub const COMMENTS_ON_THE_LIVE_WORK: Limit =
    Limit::of("comments on one project's live work", 100_000);

/// The drafts one person keeps on one reading copy.
pub const DRAFTS_PER_READING_COPY: Limit = Limit::of("drafts on one reading copy", 1_000);

impl CommentsCore {
    /// Holds an account or a guest back once they began their drafts and replies of the hour.
    /// Without accounts nobody is counted.
    async fn assert_may_give_more(&self, agent: &Agent) -> Result<(), CommentsError> {
        let Some(giver) = crate::comments::giving::counted_as(agent) else {
            return Ok(());
        };
        match self.giving.admission_about(giver, self.clock.now()).await? {
            Admission::Admitted => Ok(()),
            Admission::Wait(wait) => Err(CommentsError::TooOften { wait }),
        }
    }

    /// Counts one draft or reply begun, once it is begun, so one refused uses up nothing.
    pub(crate) async fn count_given(&self, agent: &Agent) -> Result<(), CommentsError> {
        let Some(giver) = crate::comments::giving::counted_as(agent) else {
            return Ok(());
        };

        Ok(self.giving.count_about(giver, self.clock.now()).await?)
    }

    /// How many comments a subject holds, as the agent counts it, for the limits on what it may hold.
    /// The list counted is kept a moment after each change, so it may lag a piece or two behind.
    pub(crate) async fn counted(
        &self,
        subject: Subject,
        agent: &Agent,
    ) -> Result<Counted, CommentsError> {
        let counted = self
            .comments
            .counted_on(std::slice::from_ref(&subject), agent)
            .await?;

        Ok(counted.into_iter().next().unwrap_or(Counted {
            subject,
            submitted: 0,
            not_done: 0,
            your_drafts: 0,
        }))
    }

    /// The agent's own drafts among the pieces named, oldest first; any other piece named is passed over.
    pub(crate) async fn own_drafts(
        &self,
        named: &[String],
        agent: &Agent,
    ) -> Result<Vec<CataloguedComment>, CommentsError> {
        let mut drafts = Vec::new();
        for piece in named {
            match self.found(piece, agent).await {
                Ok(found) => {
                    if found.is_draft() {
                        drafts.push(found);
                    }
                }
                Err(CommentsError::CommentNotThere) => {
                    self.assert_not_waiting_on_its_reading_copy(piece, agent)
                        .await?;
                }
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
    ) -> Result<CataloguedComment, CommentsError> {
        let named = self.found(to, agent).await?;
        let root = match named.about.replying_to() {
            Some(root) => self.found(&root.to_string(), agent).await?,
            None => named,
        };
        if root.is_draft() || root.in_the_trash {
            return Err(CommentsError::CommentNotThere);
        }

        Ok(root)
    }

    /// Begins a new piece with the command, answering with it as listed; the catalog follows from its events.
    pub(crate) async fn begun(
        &self,
        command: CommentCommand,
        agent: &Agent,
    ) -> Result<ListedComment, CommentsError> {
        let piece = CommentId::generate(self.clock.now());
        let begun = transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .begin(transaction, piece, command.clone(), agent)
                .await
        })?;

        self.listed_one(begun.ok_or(CommentsError::CommentNotThere)?)
            .await
    }

    /// Carries out a command on a piece, answering with it as listed; the catalog follows from its events.
    pub(crate) async fn changed(
        &self,
        piece: CommentId,
        command: CommentCommand,
        agent: &Agent,
    ) -> Result<ListedComment, CommentsError> {
        let changed = transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .carry_out(transaction, piece, command.clone(), agent)
                .await
        })?;

        self.listed_one(changed.ok_or(CommentsError::CommentNotThere)?)
            .await
    }

    /// Submits the drafts named together, so everyone who may see their subject's comments sees them:
    /// those the client shows, so one saved a moment before is not left out.
    /// Only the agent's own drafts are submitted; a piece submitted already, deleted, or someone else's is passed over.
    /// It answers with what was submitted, oldest first. Drafts on a copy closed by now are refused, all of them together.
    pub async fn submit(
        &self,
        named: &[String],
        agent: &Agent,
    ) -> Result<Vec<ListedComment>, CommentsError> {
        limit::assert_within(named.len())?;
        let drafts = self.own_drafts(named, agent).await?;
        let mut reading_copies: Vec<ReadingCopyLink> = drafts
            .iter()
            .filter_map(|draft| comments::reading_copy_of(&draft.about))
            .collect();
        reading_copies.sort();
        reading_copies.dedup();
        self.open_reading_copies(None, &reading_copies).await?;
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

        let submitted = transactions::retrying!(&*self.transactions, |transaction| {
            self.open_reading_copies(Some(&mut *transaction), &reading_copies)
                .await?;
            let mut submitted = Vec::new();
            for (draft, mentioned_as_guests) in drafts.iter().zip(&mentioned_as_guests) {
                let Some(submission) = submissions.get(&draft.about.subject()) else {
                    continue;
                };
                let command = CommentCommand::Submit {
                    mentioned_as_guests: mentioned_as_guests.clone(),
                    submission: submission.clone(),
                };
                submitted.extend(
                    self.service
                        .carry_out(transaction, draft.id, command, agent)
                        .await?,
                );
            }

            Ok::<_, CommentsError>(submitted)
        })?;

        self.listed(submitted).await
    }

    /// Starts a draft of a comment for the members or for the readers about something, which only whoever writes it sees until they submit it,
    /// on a reading copy while it is open. A comment for the readers is left only by the authors and owners of the copy's project.
    /// On a copy not heard of yet, as one just made is heard of a moment later, the draft is kept pending,
    /// and becomes an ordinary draft once the copy is heard of, where it fits it.
    pub async fn draft(
        &self,
        about: About,
        visibility: Visibility,
        text: Vec<CommentBlock>,
        agent: &Agent,
    ) -> Result<ListedComment, CommentsError> {
        let comment = CommentText::new(text)?;
        self.assert_about_something(&about)?;
        self.assert_may_give_more(agent).await?;
        if let About::LiveWork { project, .. } = &about {
            let project = project.clone();
            return self
                .kept_on_the_live_work(project, about, visibility, comment, agent)
                .await;
        }
        let reading_copy = comments::drafted_on(&about)?;
        if self.is_not_heard_of_yet(&reading_copy).await? {
            let pending = self
                .draft_pending(about, visibility, comment, agent)
                .await?;
            self.count_given(agent).await?;

            return Ok(pending);
        }
        let project = self.project_of_open(&reading_copy).await?;
        self.assert_may_give_on(agent, &reading_copy, &project)
            .await?;
        let counted = self
            .counted(Subject::ReadingCopy(reading_copy.clone()), agent)
            .await?;
        COMMENTS_PER_READING_COPY.assert_room_for(1, counted.submitted)?;
        DRAFTS_PER_READING_COPY.assert_room_for(1, counted.your_drafts)?;
        if visibility == Visibility::Readers {
            self.assert_may_write_for_the_readers_in(agent, &project)
                .await?;
        }
        if visibility == Visibility::Private {
            self.assert_may_write_for_themselves_in(agent, &project)
                .await?;
        }
        self.assert_mentioning_only_the_mentionable(
            agent,
            comment.mentioned(),
            &project,
            &Subject::ReadingCopy(reading_copy),
        )
        .await?;

        let drafted = self
            .begun(
                CommentCommand::Draft {
                    project,
                    about,
                    visibility,
                    text: comment,
                },
                agent,
            )
            .await?;
        self.count_given(agent).await?;

        Ok(drafted)
    }

    /// Keeps a comment on the project's live work at once, by whoever may read the project, for the members
    /// or for its writer alone, as the live work is shared with nobody else.
    async fn kept_on_the_live_work(
        &self,
        project: ProjectLink,
        about: About,
        visibility: Visibility,
        text: CommentText,
        agent: &Agent,
    ) -> Result<ListedComment, CommentsError> {
        self.assert_may_read(agent, &project).await?;
        if visibility == Visibility::Readers {
            return Err(CommentsError::NoReadersThere);
        }
        let on = Subject::LiveWork(project.clone());
        let counted = self.counted(on.clone(), agent).await?;
        COMMENTS_ON_THE_LIVE_WORK.assert_room_for(1, counted.submitted)?;
        self.assert_mentioning_only_the_mentionable(agent, text.mentioned(), &project, &on)
            .await?;

        let kept = self
            .begun(
                CommentCommand::Keep {
                    project,
                    about,
                    visibility,
                    text,
                },
                agent,
            )
            .await?;
        self.count_given(agent).await?;

        Ok(kept)
    }

    /// Replies on a piece given, sent at once, by whoever may read its project, while the copy it was given in is open.
    /// A reply to a reply is one to the piece that began the thread, as threads on a reading copy are flat.
    pub async fn reply(
        &self,
        to: &str,
        text: Vec<CommentBlock>,
        agent: &Agent,
    ) -> Result<ListedComment, CommentsError> {
        let comment = CommentText::new(text)?;
        self.assert_may_give_more(agent).await?;
        let root = self.thread_root(to, agent).await?;
        self.assert_still_open_for_feedback(&root.about).await?;
        let counted = self.counted(Subject::Comment(root.id), agent).await?;
        REPLIES_PER_COMMENT.assert_room_for(1, counted.submitted)?;
        let on = Subject::Comment(root.id);
        self.assert_mentioning_only_the_mentionable(agent, comment.mentioned(), &root.project, &on)
            .await?;
        let mentioned_as_guests = self
            .mentioned_as_guests(&comment.mentioned(), &root.project, &on)
            .await?;
        let submission = self
            .reply_submission(&on, &root.project, &comment.mentioned(), agent)
            .await?;

        let replied = self
            .begun(
                CommentCommand::Reply {
                    thread_passage: root.about.passage().map(str::to_owned),
                    project: root.project,
                    to: root.id,
                    visibility: crate::comments::seeing::of_a_reply_to(root.visibility),
                    text: comment,
                    mentioned_as_guests,
                    submission,
                },
                agent,
            )
            .await?;
        self.count_given(agent).await?;

        Ok(replied)
    }

    /// Rewrites what a comment says, for whoever wrote it; once submitted, it is marked edited.
    pub async fn rewrite(
        &self,
        comment: &str,
        text: Vec<CommentBlock>,
        agent: &Agent,
    ) -> Result<ListedComment, CommentsError> {
        let text = CommentText::new(text)?;
        let piece = self.found(comment, agent).await?;
        let before = piece.text.as_ref().ok_or(CommentsError::NotYours)?;
        let newly = text.newly_mentioned(before);
        let on = piece.about.subject();
        self.assert_mentioning_only_the_mentionable(agent, newly.clone(), &piece.project, &on)
            .await?;
        let mentioned_as_guests = self
            .mentioned_as_guests(&newly, &piece.project, &on)
            .await?;
        let thread_passage = match piece.about.replying_to() {
            Some(_) => self
                .thread_root(comment, agent)
                .await?
                .about
                .passage()
                .map(str::to_owned),
            None => None,
        };

        self.changed(
            piece.id,
            CommentCommand::Reword {
                text,
                mentioned_as_guests,
                thread_passage,
            },
            agent,
        )
        .await
    }

    /// Marks a comment submitted as done, or not done again.
    /// A draft is not there for this: only comments given are worked through.
    pub async fn mark_done(
        &self,
        comment: &str,
        done: bool,
        agent: &Agent,
    ) -> Result<ListedComment, CommentsError> {
        let piece = self.found(comment, agent).await?;
        self.assert_may(
            agent,
            Act::Write,
            &piece.project,
            CommentsError::MarkedByAuthorsAlone,
        )
        .await?;
        let command = if done {
            CommentCommand::MarkDone
        } else {
            CommentCommand::MarkNotDone
        };

        self.changed(piece.id, command, agent).await
    }
}

/// Whom the drafts and replies an agent begins are counted about, if anyone.
fn counted_as(agent: &Agent) -> Option<&str> {
    match agent {
        Agent::Account(account) => Some(account.as_str()),
        Agent::Guest(guest) => Some(guest.as_str()),
        Agent::Local | Agent::System => None,
    }
}
