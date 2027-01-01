use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event,
    EventMetadata, EventName, GuestId, Version,
};
use thiserror::Error;
use time::OffsetDateTime;

use crate::about::{About, Subject};
use crate::comment::{Comment, Mentioned};
use crate::id::{FeedbackId, SubmissionId};
use crate::link::{ProjectLink, ReadingCopyLink};
use crate::quote::Quote;

pub const KIND: AggregateType = AggregateType::of("feedback");

impl From<&FeedbackId> for AggregateId {
    fn from(id: &FeedbackId) -> Self {
        AggregateId::from(id.to_string())
    }
}

const DRAFTED: EventName = EventName::of("DRAFTED");
const REWORDED: EventName = EventName::of("REWORDED");
const SUBMITTED: EventName = EventName::of("SUBMITTED");
const MARKED_DONE: EventName = EventName::of("MARKED_DONE");
const MARKED_NOT_DONE: EventName = EventName::of("MARKED_NOT_DONE");
const DELETED: EventName = EventName::of("DELETED");
const ERASED: EventName = EventName::of("ERASED");
const MENTIONED: EventName = EventName::of("MENTIONED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

/// Who sees a piece of feedback: the members of the project, or every reader of the reading copy it is on, guests too,
/// which only the authors write for. A reply is always kept as seen by the members.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    Members,
    Readers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackCommand {
    Draft {
        project: ProjectLink,
        about: About,
        visibility: Visibility,
        comment: Comment,
    },
    /// Replies on a piece given, sent at once: the reply is drafted and submitted together.
    Reply {
        project: ProjectLink,
        to: FeedbackId,
        comment: Comment,
        mentioned_as_guests: Option<MentionedAsGuests>,
        /// The passage its thread is on, for the quote of whom it mentions.
        thread_passage: Option<String>,
        /// The submission it is sent in, alone, on its thread.
        submission: Submission,
    },
    Reword {
        comment: Comment,
        mentioned_as_guests: Option<MentionedAsGuests>,
        /// The passage its thread is on, where it is a reply, for the quote of whom it newly mentions;
        /// a piece on a passage quotes its own.
        thread_passage: Option<String>,
    },
    Submit {
        mentioned_as_guests: Option<MentionedAsGuests>,
        submission: Submission,
    },
    MarkDone,
    MarkNotDone,
    Delete(Deleter),
    /// Takes its words and its writer away as its writer leaves, asking for their comments to go,
    /// as the system; it keeps its place, so the replies on it still read.
    Erase,
}

/// The accounts a piece mentions that read it as guests, from outside its project, as the service found them,
/// and the subject shared with them that they read it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionedAsGuests {
    pub accounts: Vec<AccountId>,
    pub subject: SharedSubject,
}

/// Someone a piece mentions, as a reader of it: an account in the project,
/// an account that reads it as a guest, from outside the project, in the subject shared with it,
/// or a guest without an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MentionedReader {
    Account(AccountId),
    AccountAsGuest {
        account: AccountId,
        subject: SharedSubject,
    },
    Guest(GuestId),
}

impl MentionedReader {
    /// Someone mentioned, as the service found them to read the piece.
    fn of(who: Mentioned, mentioned_as_guests: Option<&MentionedAsGuests>) -> Self {
        match who {
            Mentioned::Account(account) => {
                match mentioned_as_guests.filter(|found| found.accounts.contains(&account)) {
                    Some(found) => Self::AccountAsGuest {
                        account,
                        subject: found.subject.clone(),
                    },
                    None => Self::Account(account),
                }
            }
            Mentioned::Guest(guest) => Self::Guest(guest),
        }
    }
}

/// What is shared with someone outside a project, where they read its feedback: for now a reading copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharedSubject {
    ReadingCopy(ReadingCopyLink),
}

/// Who deletes a piece of feedback, as the service found the agent to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deleter {
    /// Whoever wrote it.
    Writer,
    /// An owner of its project; only once it is submitted, as someone else's draft is not there for them.
    Owner,
    /// The system, as the reading copy it was given in, or the project, is deleted with it, drafts and all.
    System,
    /// The system, dropping a draft its writer left unsubmitted.
    /// It is refused once the piece is submitted, as a submission is not the sweep's to delete.
    DraftSweep,
}

/// The submission a piece was submitted in, as whoever watches its subject is told of it, once for all its pieces:
/// which submission it was, the subject it was given on, how many comments and remarks it held there,
/// the accounts to tell, and whoever gave it, where they are a guest to its project.
/// Each piece of the submission carries it, so it is heard whichever piece is heard first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submission {
    pub id: SubmissionId,
    pub subject: Subject,
    pub comments: u32,
    pub remarks: u32,
    pub watchers: Vec<Watcher>,
    pub by_a_guest: Option<GuestGiver>,
}

/// An account a submission tells, as it reads what was given: an account that may read the project,
/// or an account outside the project that reads it as a guest, in the subject shared with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Watcher {
    Account(AccountId),
    AccountAsGuest {
        account: AccountId,
        subject: SharedSubject,
    },
}

impl Watcher {
    /// The account it is.
    pub fn account(&self) -> &AccountId {
        match self {
            Self::Account(account) | Self::AccountAsGuest { account, .. } => account,
        }
    }
}

/// Whoever gave a submission as a guest to its project: the name a guest without an account went by as they gave it,
/// none for an account outside the project, which goes by its own, or where the name is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestGiver {
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackEvent {
    Drafted {
        project: ProjectLink,
        about: About,
        visibility: Visibility,
        comment: Comment,
    },
    Reworded(Comment),
    /// Submitted, in a submission whoever watches its subject is told of: a reply in one of its own, on its thread.
    /// A piece kept before submissions were told is in none.
    Submitted {
        submission: Option<Submission>,
    },
    MarkedDone,
    MarkedNotDone,
    Deleted,
    /// Its words and its writer were taken away as its writer left; it keeps what it is about.
    Erased,
    /// Whom the piece newly mentions now that others see it: everyone it mentions once it is submitted or sent,
    /// and whoever a change of it mentions anew; never whoever wrote it.
    /// Each is told as they read it, so those who read it as guests, from outside its project, come with what they read it in.
    /// It quotes the comment as it was then, and the passage its thread is on.
    Mentioned {
        readers: Vec<MentionedReader>,
        quote: Quote,
    },
    /// The piece as it stands. Once it is deleted, it holds neither what it was about nor what it said;
    /// once it is erased, it holds what it is about, but neither what it said nor who wrote it.
    Snapshotted {
        project: ProjectLink,
        about: Option<About>,
        visibility: Visibility,
        comment: Option<Comment>,
        written_by: Agent,
        written_at: OffsetDateTime,
        submitted_at: Option<OffsetDateTime>,
        edited: bool,
        done: bool,
        deleted: bool,
        erased: bool,
    },
}

/// A piece of feedback: what someone says about something in a project, a draft only they see until they submit it.
/// Once submitted, everyone who may see its subject's feedback sees it, and the authors work it through, marking it done.
/// Once deleted, its words are erased: it holds neither what it was about nor what it said.
/// Personal data: what someone wrote, who wrote it, and whom it mentions;
/// for a guest without an account, the name they went by as they submitted it, in its submission.
/// Kept so that the authors can work the feedback through, and whoever watches it is told who gave it.
/// Cleaned up: deleting a piece erases its words and the messages sent about it.
/// `feedback-erase-comments-of-guests-forgotten` collapses what a guest without an account submitted
/// into a snapshot once they are forgotten, which keeps no submission, so their name goes with it.
/// What stays is who wrote it, in which project, and when.
/// Its writer or an owner of its project may delete it.
/// `feedback-sweep-deleted-reading-copy` deletes every piece of a deleted reading copy.
/// `drop-drafts-of-closed-reading-copies` deletes the drafts left in a closed copy.
/// `feedback-drop-drafts-of-deleted-account` deletes a deleted account's drafts.
/// `feedback-drop-drafts-of-guests-gone` deletes a guest's drafts once their shut-out settled or they were forgotten.
/// What a deleted account or a forgotten guest submitted stays, unless they asked for their comments to go:
/// then it is erased, keeping its place without its words or its writer, so the replies on it still read.
/// `forget-ended-feedback` forgets the events of a deleted piece, and with them its writer, 90 days after it was deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feedback {
    project: ProjectLink,
    visibility: Visibility,
    words: Option<Words>,
    written_by: Agent,
    written_at: OffsetDateTime,
    submitted_at: Option<OffsetDateTime>,
    edited: bool,
    done: bool,
    deleted: bool,
    erased: bool,
}

/// What a piece is about, as long as it is not deleted, and what it says, as long as it is not erased either.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Words {
    about: About,
    comment: Option<Comment>,
}

impl Words {
    fn of(about: Option<&About>, comment: Option<&Comment>) -> Option<Self> {
        Some(Self {
            about: about?.clone(),
            comment: comment.cloned(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FeedbackRefused {
    #[error("a piece of feedback must be drafted before anything else can happen to it")]
    NotDraftedYet,
    #[error("a piece of feedback cannot be drafted twice")]
    AlreadyDrafted,
    #[error("a passage holds at least one character of one block, and quotes it")]
    PassageEmpty,
    #[error("only whoever wrote a piece of feedback may change it")]
    NotYours,
    #[error("only feedback submitted is worked through, never a draft")]
    NotSubmitted,
    #[error("a deleted piece of feedback accepts no changes")]
    Deleted,
    #[error("a piece of feedback submitted is no draft to drop")]
    NoLongerADraft,
    #[error("an erased piece of feedback has no writer left to change it")]
    Erased,
    #[error("a reply is sent at once, never drafted")]
    RepliesSentAtOnce,
    #[error("a reply is never marked done, as being done stays with the comment it replies to")]
    ReplyNotMarked,
}

impl Feedback {
    pub fn project(&self) -> &ProjectLink {
        &self.project
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// What it is about; none once it is deleted.
    pub fn about(&self) -> Option<&About> {
        self.words.as_ref().map(|words| &words.about)
    }

    /// What it says; none once it is deleted or erased.
    pub fn comment(&self) -> Option<&Comment> {
        self.words.as_ref().and_then(|words| words.comment.as_ref())
    }

    pub fn written_by(&self) -> &Agent {
        &self.written_by
    }

    pub fn written_at(&self) -> OffsetDateTime {
        self.written_at
    }

    /// When it was submitted; until then it is a draft.
    pub fn submitted_at(&self) -> Option<OffsetDateTime> {
        self.submitted_at
    }

    pub fn is_draft(&self) -> bool {
        self.submitted_at.is_none()
    }

    /// Whether what it says was changed after it was submitted.
    pub fn is_edited(&self) -> bool {
        self.edited
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    pub fn is_deleted(&self) -> bool {
        self.deleted
    }

    /// Whether its words and its writer were taken away as its writer left; it still holds its place.
    pub fn is_erased(&self) -> bool {
        self.erased
    }

    fn assert_by_its_writer(&self, agent: &Agent) -> Result<(), FeedbackRefused> {
        if self.erased {
            return Err(FeedbackRefused::Erased);
        }
        if agent == &self.written_by {
            Ok(())
        } else {
            Err(FeedbackRefused::NotYours)
        }
    }

    /// Whether it replies to another piece, being on a thread rather than on a subject itself.
    pub fn is_reply(&self) -> bool {
        self.about()
            .is_some_and(|about| about.replying_to().is_some())
    }

    /// The text of the passage it is on, while it still says what it is about.
    fn passage(&self) -> Option<&str> {
        self.about().and_then(About::passage)
    }

    fn assert_not_a_reply(&self) -> Result<(), FeedbackRefused> {
        if self.is_reply() {
            Err(FeedbackRefused::ReplyNotMarked)
        } else {
            Ok(())
        }
    }

    fn assert_submitted(&self) -> Result<(), FeedbackRefused> {
        if self.is_draft() {
            Err(FeedbackRefused::NotSubmitted)
        } else {
            Ok(())
        }
    }

    fn assert_still_a_draft(&self) -> Result<(), FeedbackRefused> {
        if self.is_draft() {
            Ok(())
        } else {
            Err(FeedbackRefused::NoLongerADraft)
        }
    }
}

/// Whom a piece tells of being mentioned, each as they read it, leaving out whoever wrote it;
/// nothing where nobody is left.
fn told_of(
    mentioned: Vec<Mentioned>,
    writer: &Agent,
    mentioned_as_guests: Option<MentionedAsGuests>,
    quote: impl FnOnce() -> Quote,
) -> Option<FeedbackEvent> {
    let readers: Vec<MentionedReader> = mentioned
        .into_iter()
        .filter(|who| !who.is(writer))
        .map(|who| MentionedReader::of(who, mentioned_as_guests.as_ref()))
        .collect();

    (!readers.is_empty()).then(|| FeedbackEvent::Mentioned {
        readers,
        quote: quote(),
    })
}

impl Event for FeedbackEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Drafted { .. } => DRAFTED,
            Self::Reworded(_) => REWORDED,
            Self::Submitted { .. } => SUBMITTED,
            Self::MarkedDone => MARKED_DONE,
            Self::MarkedNotDone => MARKED_NOT_DONE,
            Self::Deleted => DELETED,
            Self::Erased => ERASED,
            Self::Mentioned { .. } => MENTIONED,
            Self::Snapshotted { .. } => SNAPSHOTTED,
        }
    }

    fn version(&self) -> Version {
        Version::ZERO
    }

    fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshotted { .. })
    }
}

impl Aggregate for Feedback {
    type Command = FeedbackCommand;
    type Event = FeedbackEvent;
    type Error = FeedbackRefused;

    const KIND: AggregateType = KIND;

    fn context(&self) -> AggregateContext {
        AggregateContext::default().with(context::PROJECT, self.project.to_string())
    }

    fn begin(
        command: FeedbackCommand,
        agent: &Agent,
    ) -> Result<Vec<FeedbackEvent>, FeedbackRefused> {
        match command {
            FeedbackCommand::Draft {
                project,
                about,
                visibility,
                comment,
            } => {
                if about.replying_to().is_some() {
                    return Err(FeedbackRefused::RepliesSentAtOnce);
                }
                if !about.holds_something() {
                    return Err(FeedbackRefused::PassageEmpty);
                }

                Ok(vec![FeedbackEvent::Drafted {
                    project,
                    about,
                    visibility,
                    comment,
                }])
            }
            FeedbackCommand::Reply {
                project,
                to,
                comment,
                mentioned_as_guests,
                thread_passage,
                submission,
            } => {
                let mentioned = told_of(comment.mentioned(), agent, mentioned_as_guests, || {
                    Quote::of(&comment, thread_passage.as_deref())
                });

                Ok([
                    FeedbackEvent::Drafted {
                        project,
                        about: About::Feedback { feedback: to },
                        visibility: Visibility::Members,
                        comment,
                    },
                    FeedbackEvent::Submitted {
                        submission: Some(submission),
                    },
                ]
                .into_iter()
                .chain(mentioned)
                .collect())
            }
            _ => Err(FeedbackRefused::NotDraftedYet),
        }
    }

    fn from_first(event: &FeedbackEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            FeedbackEvent::Drafted {
                project,
                about,
                visibility,
                comment,
            } => Some(Self {
                project: project.clone(),
                visibility: *visibility,
                words: Some(Words {
                    about: about.clone(),
                    comment: Some(comment.clone()),
                }),
                written_by: metadata.agent.clone(),
                written_at: metadata.occurred_at,
                submitted_at: None,
                edited: false,
                done: false,
                deleted: false,
                erased: false,
            }),
            FeedbackEvent::Snapshotted {
                project,
                about,
                visibility,
                comment,
                written_by,
                written_at,
                submitted_at,
                edited,
                done,
                deleted,
                erased,
            } => Some(Self {
                project: project.clone(),
                visibility: *visibility,
                words: Words::of(about.as_ref(), comment.as_ref()),
                written_by: written_by.clone(),
                written_at: *written_at,
                submitted_at: *submitted_at,
                edited: *edited,
                done: *done,
                deleted: *deleted,
                erased: *erased,
            }),
            _ => None,
        }
    }

    fn decide(
        &self,
        command: FeedbackCommand,
        agent: &Agent,
    ) -> Result<Vec<FeedbackEvent>, FeedbackRefused> {
        if self.deleted {
            return Err(FeedbackRefused::Deleted);
        }

        match command {
            FeedbackCommand::Draft { .. } | FeedbackCommand::Reply { .. } => {
                Err(FeedbackRefused::AlreadyDrafted)
            }
            FeedbackCommand::Reword {
                comment: to,
                mentioned_as_guests,
                thread_passage,
            } => {
                self.assert_by_its_writer(agent)?;
                if self.comment() == Some(&to) {
                    return Ok(vec![]);
                }
                let mentioned = match (self.is_draft(), self.comment()) {
                    (false, Some(before)) => told_of(
                        to.newly_mentioned(before),
                        &self.written_by,
                        mentioned_as_guests,
                        || Quote::of(&to, self.passage().or(thread_passage.as_deref())),
                    ),
                    _ => None,
                };

                Ok([FeedbackEvent::Reworded(to)]
                    .into_iter()
                    .chain(mentioned)
                    .collect())
            }
            FeedbackCommand::Submit {
                mentioned_as_guests,
                submission,
            } => {
                self.assert_by_its_writer(agent)?;
                if !self.is_draft() {
                    return Ok(vec![]);
                }
                let mentioned = self.comment().and_then(|comment| {
                    told_of(
                        comment.mentioned(),
                        &self.written_by,
                        mentioned_as_guests,
                        || Quote::of(comment, self.passage()),
                    )
                });

                Ok([FeedbackEvent::Submitted {
                    submission: Some(submission),
                }]
                .into_iter()
                .chain(mentioned)
                .collect())
            }
            FeedbackCommand::MarkDone => {
                self.assert_not_a_reply()?;
                self.assert_submitted()?;
                if self.done {
                    return Ok(vec![]);
                }

                Ok(vec![FeedbackEvent::MarkedDone])
            }
            FeedbackCommand::MarkNotDone => {
                self.assert_not_a_reply()?;
                self.assert_submitted()?;
                if !self.done {
                    return Ok(vec![]);
                }

                Ok(vec![FeedbackEvent::MarkedNotDone])
            }
            FeedbackCommand::Delete(by) => {
                match by {
                    Deleter::Writer => self.assert_by_its_writer(agent)?,
                    Deleter::Owner => self.assert_submitted()?,
                    Deleter::System => {}
                    Deleter::DraftSweep => self.assert_still_a_draft()?,
                }

                Ok(vec![FeedbackEvent::Deleted])
            }
            FeedbackCommand::Erase => {
                self.assert_submitted()?;
                if self.erased {
                    return Ok(vec![]);
                }

                Ok(vec![FeedbackEvent::Erased])
            }
        }
    }

    fn apply(&mut self, event: &FeedbackEvent, metadata: &EventMetadata) {
        match event {
            FeedbackEvent::Drafted { .. } => {}
            FeedbackEvent::Reworded(to) => {
                if let Some(words) = &mut self.words {
                    words.comment = Some(to.clone());
                }
                self.edited |= !self.is_draft();
            }
            FeedbackEvent::Submitted { .. } => self.submitted_at = Some(metadata.occurred_at),
            FeedbackEvent::MarkedDone => self.done = true,
            FeedbackEvent::MarkedNotDone => self.done = false,
            FeedbackEvent::Deleted => {
                self.deleted = true;
                self.words = None;
            }
            FeedbackEvent::Erased => {
                self.erased = true;
                if let Some(words) = &mut self.words {
                    words.comment = None;
                }
                self.written_by = Agent::System;
            }
            FeedbackEvent::Mentioned { .. } => {}
            FeedbackEvent::Snapshotted {
                project,
                about,
                visibility,
                comment,
                written_by,
                written_at,
                submitted_at,
                edited,
                done,
                deleted,
                erased,
            } => {
                self.project = project.clone();
                self.visibility = *visibility;
                self.words = Words::of(about.as_ref(), comment.as_ref());
                self.written_by = written_by.clone();
                self.written_at = *written_at;
                self.submitted_at = *submitted_at;
                self.edited = *edited;
                self.done = *done;
                self.deleted = *deleted;
                self.erased = *erased;
            }
        }
    }

    fn has_ended(&self) -> bool {
        self.deleted
    }

    fn snapshot(&self) -> FeedbackEvent {
        FeedbackEvent::Snapshotted {
            project: self.project.clone(),
            about: self.about().cloned(),
            visibility: self.visibility,
            comment: self.comment().cloned(),
            written_by: self.written_by.clone(),
            written_at: self.written_at,
            submitted_at: self.submitted_at,
            edited: self.edited,
            done: self.done,
            deleted: self.deleted,
            erased: self.erased,
        }
    }
}
