use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event,
    EventMetadata, EventName, GuestId, Version,
};
use thiserror::Error;
use time::OffsetDateTime;

use crate::about::{About, Subject};
use crate::comment::{CommentText, Mentioned};
use crate::id::{CommentId, SubmissionId};
use crate::link::{ProjectLink, ReadingCopyLink};
use crate::quote::Quote;

pub const KIND: AggregateType = AggregateType::of("comment");

impl From<&CommentId> for AggregateId {
    fn from(id: &CommentId) -> Self {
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
const VISIBILITY_CHANGED: EventName = EventName::of("VISIBILITY_CHANGED");
const TRASHED: EventName = EventName::of("TRASHED");
const RESTORED: EventName = EventName::of("RESTORED");

/// Who sees a comment: the members of the project, every reader of the reading copy it is on, guests too,
/// which only the authors write for, or its writer alone, which only a member writes.
/// A reply is kept as seen by the members, or by its writer alone in the thread of a comment seen so.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    Members,
    Readers,
    Private,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentCommand {
    Draft {
        project: ProjectLink,
        about: About,
        visibility: Visibility,
        text: CommentText,
    },
    /// Keeps a comment at once, with no one to submit it to: it is drafted and submitted together,
    /// telling whoever it mentions unless its writer alone sees it.
    Keep {
        project: ProjectLink,
        about: About,
        visibility: Visibility,
        text: CommentText,
    },
    /// Replies on a piece given, sent at once: the reply is drafted and submitted together.
    Reply {
        project: ProjectLink,
        to: CommentId,
        visibility: Visibility,
        text: CommentText,
        mentioned_as_guests: Option<MentionedAsGuests>,
        /// The passage its thread is on, for the quote of whom it mentions.
        thread_passage: Option<String>,
        /// The submission it is sent in, alone, on its thread.
        submission: Submission,
    },
    Reword {
        text: CommentText,
        mentioned_as_guests: Option<MentionedAsGuests>,
        /// The passage its thread is on, where it is a reply, for the quote of whom it newly mentions;
        /// a piece on a passage quotes its own.
        thread_passage: Option<String>,
    },
    Submit {
        mentioned_as_guests: Option<MentionedAsGuests>,
        submission: Submission,
    },
    /// Changes who sees it, by its writer. A reply is changed only as its thread, with the comment it replies to.
    /// Widening what only its writer saw tells whoever it mentions, as if it were new.
    ChangeVisibility {
        to: Visibility,
        as_its_thread: bool,
        mentioned_as_guests: Option<MentionedAsGuests>,
        /// The passage its thread is on, where it is a reply, for the quote of whom it mentions.
        thread_passage: Option<String>,
    },
    MarkDone,
    MarkNotDone,
    /// Puts it into the project's trash until the time given, by whoever could delete it,
    /// telling how many replies it holds, which wait with it.
    Trash {
        until: OffsetDateTime,
        by: Deleter,
        replies: u32,
    },
    /// Takes it out of the trash, back where it was, its words and its replies with it.
    Restore,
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

/// What is shared with someone outside a project, where they read its comments: for now a reading copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharedSubject {
    ReadingCopy(ReadingCopyLink),
}

/// Who deletes a comment, as the service found the agent to be.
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
/// which submission it was, the subject it was given on, how many comments it held there,
/// the accounts to tell, and whoever gave it, where they are a guest to its project.
/// Each piece of the submission carries it, so it is heard whichever piece is heard first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submission {
    pub id: SubmissionId,
    pub subject: Subject,
    pub comments: u32,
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
pub enum CommentEvent {
    Drafted {
        project: ProjectLink,
        about: About,
        visibility: Visibility,
        text: CommentText,
    },
    Reworded(CommentText),
    /// Submitted, in a submission whoever watches its subject is told of: a reply in one of its own, on its thread.
    /// A piece kept before submissions were told is in none.
    Submitted {
        submission: Option<Submission>,
    },
    /// Who sees it changed, by its writer.
    VisibilityChanged(Visibility),
    MarkedDone,
    MarkedNotDone,
    /// It went into the project's trash until the time given, as told to whoever lists the trash.
    Trashed {
        until: OffsetDateTime,
        told: TrashedTold,
    },
    /// It came out of the trash, back where it was.
    Restored,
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
        text: Option<CommentText>,
        written_by: Agent,
        written_at: OffsetDateTime,
        submitted_at: Option<OffsetDateTime>,
        edited: bool,
        done: bool,
        deleted: bool,
        erased: bool,
        trashed_until: Option<OffsetDateTime>,
    },
}

/// What is told of a comment going into the trash, so the trash can list it: the start of what it said,
/// what it was given on (a reading copy, or for a reply the comment it answers), how many replies wait with it,
/// and whether its writer alone saw it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrashedTold {
    pub title: String,
    pub on: Option<Subject>,
    pub replies: u32,
    pub private: bool,
}

/// A comment: what someone says about something in a project, a draft only they see until they submit it.
/// Once submitted, everyone who may see its subject's comments sees it, and the authors work it through, marking it done.
/// Once deleted, its words are erased: it holds neither what it was about nor what it said.
/// Personal data: what someone wrote, who wrote it, and whom it mentions;
/// for a guest without an account, the name they went by as they submitted it, in its submission.
/// Kept so that the authors can work the comments through, and whoever watches it is told who gave it.
/// Cleaned up: deleting a piece erases its words and the messages sent about it.
/// `comments-erase-comments-of-guests-forgotten` collapses what a guest without an account submitted
/// into a snapshot once they are forgotten, which keeps no submission, so their name goes with it.
/// What stays is who wrote it, in which project, and when.
/// Its writer or an owner of its project may delete it.
/// `comments-sweep-deleted-reading-copy` deletes every piece of a deleted reading copy.
/// `drop-drafts-of-closed-reading-copies` deletes the drafts left in a closed copy.
/// `comments-drop-drafts-of-deleted-account` deletes a deleted account's drafts.
/// `comments-drop-drafts-of-guests-gone` deletes a guest's drafts once their shut-out settled or they were forgotten.
/// What a deleted account or a forgotten guest submitted stays, unless they asked for their comments to go:
/// then it is erased, keeping its place without its words or its writer, so the replies on it still read.
/// `forget-ended-comments` forgets the events of a deleted piece, and with them its writer, 90 days after it was deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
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
    trashed_until: Option<OffsetDateTime>,
}

/// What a piece is about, as long as it is not deleted, and what it says, as long as it is not erased either.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Words {
    about: About,
    text: Option<CommentText>,
}

impl Words {
    fn of(about: Option<&About>, text: Option<&CommentText>) -> Option<Self> {
        Some(Self {
            about: about?.clone(),
            text: text.cloned(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommentRefused {
    #[error("a comment must be drafted before anything else can happen to it")]
    NotDraftedYet,
    #[error("a comment cannot be drafted twice")]
    AlreadyDrafted,
    #[error("a passage holds at least one character of one block, and quotes it")]
    PassageEmpty,
    #[error("only whoever wrote a comment may change it")]
    NotYours,
    #[error("only comments submitted are worked through, never a draft")]
    NotSubmitted,
    #[error("a deleted comment accepts no changes")]
    Deleted,
    #[error("a comment submitted is no draft to drop")]
    NoLongerADraft,
    #[error("an erased comment has no writer left to change it")]
    Erased,
    #[error("a reply is sent at once, never drafted")]
    RepliesSentAtOnce,
    #[error("a reply is never marked done, as being done stays with the comment it replies to")]
    ReplyNotMarked,
    #[error("a reply is seen as the comment it replies to, and changes only with it")]
    ReplyFollowsItsThread,
    #[error("a comment in the trash accepts no changes but being restored or deleted for good")]
    Trashed,
    #[error("a comment not in the trash cannot be restored")]
    NotTrashed,
    #[error("a draft is deleted for good, never put into the trash")]
    DraftNotTrashed,
}

impl Comment {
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
    pub fn text(&self) -> Option<&CommentText> {
        self.words.as_ref().and_then(|words| words.text.as_ref())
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

    /// Whether it lies in the project's trash.
    pub fn is_trashed(&self) -> bool {
        self.trashed_until.is_some()
    }

    /// Until when it lies in the trash, if it does.
    pub fn trashed_until(&self) -> Option<OffsetDateTime> {
        self.trashed_until
    }

    /// What the trash is told of it as it goes in, holding so many replies.
    fn told_as_trashed(&self, replies: u32) -> TrashedTold {
        TrashedTold {
            title: self.text().map(crate::quote::title_of).unwrap_or_default(),
            on: self.about().map(|about| about.subject()),
            replies,
            private: self.tells_nobody(),
        }
    }

    fn assert_may_be_deleted(&self, by: Deleter, agent: &Agent) -> Result<(), CommentRefused> {
        match by {
            Deleter::Writer => self.assert_by_its_writer(agent),
            Deleter::Owner => self.assert_submitted(),
            Deleter::System => Ok(()),
            Deleter::DraftSweep => self.assert_still_a_draft(),
        }
    }

    /// Whether its words and its writer were taken away as its writer left; it still holds its place.
    pub fn is_erased(&self) -> bool {
        self.erased
    }

    /// Whether it is its writer's alone, so submitting it, sending it or changing it tells nobody, nor anyone it mentions.
    fn tells_nobody(&self) -> bool {
        self.visibility == Visibility::Private
    }

    fn assert_by_its_writer(&self, agent: &Agent) -> Result<(), CommentRefused> {
        if self.erased {
            return Err(CommentRefused::Erased);
        }
        if agent == &self.written_by {
            Ok(())
        } else {
            Err(CommentRefused::NotYours)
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

    fn assert_not_a_reply(&self) -> Result<(), CommentRefused> {
        if self.is_reply() {
            Err(CommentRefused::ReplyNotMarked)
        } else {
            Ok(())
        }
    }

    fn assert_submitted(&self) -> Result<(), CommentRefused> {
        if self.is_draft() {
            Err(CommentRefused::NotSubmitted)
        } else {
            Ok(())
        }
    }

    fn assert_still_a_draft(&self) -> Result<(), CommentRefused> {
        if self.is_draft() {
            Ok(())
        } else {
            Err(CommentRefused::NoLongerADraft)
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
) -> Option<CommentEvent> {
    let readers: Vec<MentionedReader> = mentioned
        .into_iter()
        .filter(|who| !who.is(writer))
        .map(|who| MentionedReader::of(who, mentioned_as_guests.as_ref()))
        .collect();

    (!readers.is_empty()).then(|| CommentEvent::Mentioned {
        readers,
        quote: quote(),
    })
}

impl Event for CommentEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Drafted { .. } => DRAFTED,
            Self::Reworded(_) => REWORDED,
            Self::Submitted { .. } => SUBMITTED,
            Self::VisibilityChanged(_) => VISIBILITY_CHANGED,
            Self::MarkedDone => MARKED_DONE,
            Self::MarkedNotDone => MARKED_NOT_DONE,
            Self::Trashed { .. } => TRASHED,
            Self::Restored => RESTORED,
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

impl Aggregate for Comment {
    type Command = CommentCommand;
    type Event = CommentEvent;
    type Error = CommentRefused;

    const KIND: AggregateType = KIND;

    fn context(&self) -> AggregateContext {
        AggregateContext::default().with(context::PROJECT, self.project.to_string())
    }

    fn begin(command: CommentCommand, agent: &Agent) -> Result<Vec<CommentEvent>, CommentRefused> {
        match command {
            CommentCommand::Draft {
                project,
                about,
                visibility,
                text: comment,
            } => {
                if about.replying_to().is_some() {
                    return Err(CommentRefused::RepliesSentAtOnce);
                }
                if !about.holds_something() {
                    return Err(CommentRefused::PassageEmpty);
                }

                Ok(vec![CommentEvent::Drafted {
                    project,
                    about,
                    visibility,
                    text: comment,
                }])
            }
            CommentCommand::Keep {
                project,
                about,
                visibility,
                text,
            } => {
                if about.replying_to().is_some() {
                    return Err(CommentRefused::RepliesSentAtOnce);
                }
                if !about.holds_something() {
                    return Err(CommentRefused::PassageEmpty);
                }
                let told = visibility != Visibility::Private;
                let mentioned = told
                    .then(|| {
                        told_of(text.mentioned(), agent, None, || {
                            Quote::of(&text, about.passage())
                        })
                    })
                    .flatten();

                Ok([
                    CommentEvent::Drafted {
                        project,
                        about,
                        visibility,
                        text,
                    },
                    CommentEvent::Submitted { submission: None },
                ]
                .into_iter()
                .chain(mentioned)
                .collect())
            }
            CommentCommand::Reply {
                project,
                to,
                visibility,
                text: comment,
                mentioned_as_guests,
                thread_passage,
                submission,
            } => {
                let told = visibility != Visibility::Private;
                let mentioned = told
                    .then(|| {
                        told_of(comment.mentioned(), agent, mentioned_as_guests, || {
                            Quote::of(&comment, thread_passage.as_deref())
                        })
                    })
                    .flatten();

                Ok([
                    CommentEvent::Drafted {
                        project,
                        about: About::Comment { comment: to },
                        visibility,
                        text: comment,
                    },
                    CommentEvent::Submitted {
                        submission: told.then_some(submission),
                    },
                ]
                .into_iter()
                .chain(mentioned)
                .collect())
            }
            _ => Err(CommentRefused::NotDraftedYet),
        }
    }

    fn from_first(event: &CommentEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            CommentEvent::Drafted {
                project,
                about,
                visibility,
                text: comment,
            } => Some(Self {
                project: project.clone(),
                visibility: *visibility,
                words: Some(Words {
                    about: about.clone(),
                    text: Some(comment.clone()),
                }),
                written_by: metadata.agent.clone(),
                written_at: metadata.occurred_at,
                submitted_at: None,
                edited: false,
                done: false,
                deleted: false,
                erased: false,
                trashed_until: None,
            }),
            CommentEvent::Snapshotted {
                project,
                about,
                visibility,
                text: comment,
                written_by,
                written_at,
                submitted_at,
                edited,
                done,
                deleted,
                erased,
                trashed_until,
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
                trashed_until: *trashed_until,
            }),
            _ => None,
        }
    }

    fn decide(
        &self,
        command: CommentCommand,
        agent: &Agent,
    ) -> Result<Vec<CommentEvent>, CommentRefused> {
        if self.deleted {
            return Err(CommentRefused::Deleted);
        }
        if self.is_trashed() {
            return self.decide_in_the_trash(command, agent);
        }

        match command {
            CommentCommand::Draft { .. }
            | CommentCommand::Keep { .. }
            | CommentCommand::Reply { .. } => Err(CommentRefused::AlreadyDrafted),
            CommentCommand::Reword {
                text: to,
                mentioned_as_guests,
                thread_passage,
            } => {
                self.assert_by_its_writer(agent)?;
                if self.text() == Some(&to) {
                    return Ok(vec![]);
                }
                let mentioned = match (self.is_draft() || self.tells_nobody(), self.text()) {
                    (false, Some(before)) => told_of(
                        to.newly_mentioned(before),
                        &self.written_by,
                        mentioned_as_guests,
                        || Quote::of(&to, self.passage().or(thread_passage.as_deref())),
                    ),
                    _ => None,
                };

                Ok([CommentEvent::Reworded(to)]
                    .into_iter()
                    .chain(mentioned)
                    .collect())
            }
            CommentCommand::Submit {
                mentioned_as_guests,
                submission,
            } => {
                self.assert_by_its_writer(agent)?;
                if !self.is_draft() {
                    return Ok(vec![]);
                }
                let mentioned = self
                    .text()
                    .filter(|_| !self.tells_nobody())
                    .and_then(|comment| {
                        told_of(
                            comment.mentioned(),
                            &self.written_by,
                            mentioned_as_guests,
                            || Quote::of(comment, self.passage()),
                        )
                    });

                Ok([CommentEvent::Submitted {
                    submission: (!self.tells_nobody()).then_some(submission),
                }]
                .into_iter()
                .chain(mentioned)
                .collect())
            }
            CommentCommand::ChangeVisibility {
                to,
                as_its_thread,
                mentioned_as_guests,
                thread_passage,
            } => {
                self.assert_by_its_writer(agent)?;
                if self.is_reply() != as_its_thread {
                    return Err(CommentRefused::ReplyFollowsItsThread);
                }
                if self.visibility == to {
                    return Ok(vec![]);
                }
                let mentioned = match (self.tells_nobody() && !self.is_draft(), self.text()) {
                    (true, Some(text)) => told_of(
                        text.mentioned(),
                        &self.written_by,
                        mentioned_as_guests,
                        || Quote::of(text, self.passage().or(thread_passage.as_deref())),
                    ),
                    _ => None,
                };

                Ok([CommentEvent::VisibilityChanged(to)]
                    .into_iter()
                    .chain(mentioned)
                    .collect())
            }
            CommentCommand::MarkDone => {
                self.assert_not_a_reply()?;
                self.assert_submitted()?;
                if self.done {
                    return Ok(vec![]);
                }

                Ok(vec![CommentEvent::MarkedDone])
            }
            CommentCommand::MarkNotDone => {
                self.assert_not_a_reply()?;
                self.assert_submitted()?;
                if !self.done {
                    return Ok(vec![]);
                }

                Ok(vec![CommentEvent::MarkedNotDone])
            }
            CommentCommand::Trash { until, by, replies } => {
                self.assert_may_be_deleted(by, agent)?;
                if self.is_draft() {
                    return Err(CommentRefused::DraftNotTrashed);
                }

                Ok(vec![CommentEvent::Trashed {
                    until,
                    told: self.told_as_trashed(replies),
                }])
            }
            CommentCommand::Restore => Err(CommentRefused::NotTrashed),
            CommentCommand::Delete(by) => {
                self.assert_may_be_deleted(by, agent)?;

                Ok(vec![CommentEvent::Deleted])
            }
            CommentCommand::Erase => {
                self.assert_submitted()?;
                if self.erased {
                    return Ok(vec![]);
                }

                Ok(vec![CommentEvent::Erased])
            }
        }
    }

    fn apply(&mut self, event: &CommentEvent, metadata: &EventMetadata) {
        match event {
            CommentEvent::Drafted { .. } => {}
            CommentEvent::Reworded(to) => {
                if let Some(words) = &mut self.words {
                    words.text = Some(to.clone());
                }
                self.edited |= !self.is_draft();
            }
            CommentEvent::Submitted { .. } => self.submitted_at = Some(metadata.occurred_at),
            CommentEvent::VisibilityChanged(to) => self.visibility = *to,
            CommentEvent::MarkedDone => self.done = true,
            CommentEvent::MarkedNotDone => self.done = false,
            CommentEvent::Trashed { until, .. } => self.trashed_until = Some(*until),
            CommentEvent::Restored => self.trashed_until = None,
            CommentEvent::Deleted => {
                self.deleted = true;
                self.words = None;
                self.trashed_until = None;
            }
            CommentEvent::Erased => {
                self.erased = true;
                if let Some(words) = &mut self.words {
                    words.text = None;
                }
                self.written_by = Agent::System;
            }
            CommentEvent::Mentioned { .. } => {}
            CommentEvent::Snapshotted {
                project,
                about,
                visibility,
                text: comment,
                written_by,
                written_at,
                submitted_at,
                edited,
                done,
                deleted,
                erased,
                trashed_until,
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
                self.trashed_until = *trashed_until;
            }
        }
    }

    fn has_ended(&self) -> bool {
        self.deleted
    }

    fn snapshot(&self) -> CommentEvent {
        CommentEvent::Snapshotted {
            project: self.project.clone(),
            about: self.about().cloned(),
            visibility: self.visibility,
            text: self.text().cloned(),
            written_by: self.written_by.clone(),
            written_at: self.written_at,
            submitted_at: self.submitted_at,
            edited: self.edited,
            done: self.done,
            deleted: self.deleted,
            erased: self.erased,
            trashed_until: self.trashed_until,
        }
    }
}

impl Comment {
    /// What may happen to it while it lies in the trash: being restored, deleted for good, or erased as its writer left;
    /// put into the trash again, it stays until the time it was given first.
    fn decide_in_the_trash(
        &self,
        command: CommentCommand,
        agent: &Agent,
    ) -> Result<Vec<CommentEvent>, CommentRefused> {
        match command {
            CommentCommand::Trash { .. } => Ok(vec![]),
            CommentCommand::Restore => Ok(vec![CommentEvent::Restored]),
            CommentCommand::Delete(by) => {
                self.assert_may_be_deleted(by, agent)?;

                Ok(vec![CommentEvent::Deleted])
            }
            CommentCommand::Erase => {
                if self.erased {
                    return Ok(vec![]);
                }

                Ok(vec![CommentEvent::Erased])
            }
            _ => Err(CommentRefused::Trashed),
        }
    }
}
