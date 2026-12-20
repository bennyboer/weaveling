mod watches;

pub use watches::watches_codec;

use crate::watches::StoredSubject;

use clock::text;
use eventsourcing::{AccountId, Agent, Codec, GuestId};
use std::str::FromStr;

use feedback_core::{
    About, BlockPath, Comment, CommentBlock, CommentRun, FeedbackEvent, FeedbackId, FeedbackKind,
    GuestGiver, Mentioned, MentionedReader, ProjectLink, Quote, Quoted, ReadingCopyLink,
    ReadingCopyPlace, SceneLink, SectionLink, SharedSubject, Subject, Submission, SubmissionId,
    Watcher,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// The submission a piece was submitted in, as the store keeps it.
#[derive(Serialize, Deserialize)]
struct StoredSubmission {
    id: String,
    subject: StoredSubject,
    comments: u32,
    remarks: u32,
    watchers: Vec<StoredWatcher>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by_a_guest: Option<StoredGuestGiver>,
}

/// An account a submission tells, as the store keeps it.
#[derive(Serialize, Deserialize)]
enum StoredWatcher {
    Account(String),
    AccountAsGuest {
        account: String,
        subject: StoredSharedSubject,
    },
}

/// Whoever gave a submission as a guest to its project, as the store keeps them.
#[derive(Serialize, Deserialize)]
struct StoredGuestGiver {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

impl From<&Watcher> for StoredWatcher {
    fn from(watcher: &Watcher) -> Self {
        match watcher {
            Watcher::Account(account) => Self::Account(account.to_string()),
            Watcher::AccountAsGuest { account, subject } => Self::AccountAsGuest {
                account: account.to_string(),
                subject: StoredSharedSubject::from(subject),
            },
        }
    }
}

impl From<StoredWatcher> for Watcher {
    fn from(stored: StoredWatcher) -> Self {
        match stored {
            StoredWatcher::Account(account) => Self::Account(AccountId::from(account.as_str())),
            StoredWatcher::AccountAsGuest { account, subject } => Self::AccountAsGuest {
                account: AccountId::from(account.as_str()),
                subject: SharedSubject::from(subject),
            },
        }
    }
}

/// A piece of feedback's event as the event store keeps it.
/// Its form is the store's own, apart from the aggregate's and the contract's, so it changes only together with what reads it back.
#[derive(Serialize, Deserialize)]
enum StoredFeedbackEvent {
    Drafted {
        project: String,
        about: StoredAbout,
        #[serde(default)]
        kind: StoredKind,
        comment: Vec<StoredBlock>,
    },
    Reworded {
        comment: Vec<StoredBlock>,
    },
    Submitted {
        #[serde(default)]
        submission: Option<StoredSubmission>,
    },
    MarkedDone,
    MarkedNotDone,
    Deleted,
    Erased,
    Mentioned {
        readers: Vec<StoredMentionedReader>,
        #[serde(default)]
        quote: StoredQuote,
    },
    /// Once the piece is deleted, it holds neither what it was about nor what it said;
    /// once it is erased, it holds what it is about, but neither what it said nor who wrote it.
    Snapshotted {
        project: String,
        about: Option<StoredAbout>,
        #[serde(default)]
        kind: StoredKind,
        comment: Option<Vec<StoredBlock>>,
        written_by: StoredAgent,
        written_at: String,
        submitted_at: Option<String>,
        edited: bool,
        done: bool,
        deleted: bool,
        erased: bool,
    },
}

/// What a piece is, as stored; a piece stored before it had a kind is a comment.
#[derive(Serialize, Deserialize, Default, Clone, Copy)]
enum StoredKind {
    #[default]
    Comment,
    Remark,
}

impl From<FeedbackKind> for StoredKind {
    fn from(kind: FeedbackKind) -> Self {
        match kind {
            FeedbackKind::Comment => Self::Comment,
            FeedbackKind::Remark => Self::Remark,
        }
    }
}

impl From<StoredKind> for FeedbackKind {
    fn from(stored: StoredKind) -> Self {
        match stored {
            StoredKind::Comment => Self::Comment,
            StoredKind::Remark => Self::Remark,
        }
    }
}

#[derive(Serialize, Deserialize)]
enum StoredAbout {
    ReadingCopy {
        reading_copy: String,
        place: StoredPlace,
    },
    Feedback {
        feedback: String,
    },
}

#[derive(Serialize, Deserialize)]
enum StoredPlace {
    Passage {
        scene: String,
        block_path: Vec<u32>,
        from: u32,
        to: u32,
        quote: String,
    },
    Scene(String),
    Section(String),
    Whole,
}

#[derive(Serialize, Deserialize)]
enum StoredBlock {
    Paragraph(Vec<StoredRun>),
    List {
        ordered: bool,
        items: Vec<Vec<StoredRun>>,
    },
    Quote(Vec<StoredRun>),
}

#[derive(Serialize, Deserialize)]
enum StoredRun {
    Text {
        text: String,
        emphasis: bool,
        strong: bool,
        link: Option<String>,
    },
    Break,
    Mention {
        who: StoredMentioned,
    },
}

/// What a mention quotes: the passage its thread is on, and what the comment said.
#[derive(Serialize, Deserialize, Default)]
struct StoredQuote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    passage: Option<String>,
    said: Vec<StoredQuoted>,
}

#[derive(Serialize, Deserialize)]
enum StoredQuoted {
    Text(String),
    Mention(StoredMentioned),
}

impl From<&Quote> for StoredQuote {
    fn from(quote: &Quote) -> Self {
        Self {
            passage: quote.passage.clone(),
            said: quote
                .said
                .iter()
                .map(|stretch| match stretch {
                    Quoted::Text(text) => StoredQuoted::Text(text.clone()),
                    Quoted::Mention(who) => StoredQuoted::Mention(StoredMentioned::from(who)),
                })
                .collect(),
        }
    }
}

impl From<StoredQuote> for Quote {
    fn from(stored: StoredQuote) -> Self {
        Self {
            passage: stored.passage,
            said: stored
                .said
                .into_iter()
                .map(|stretch| match stretch {
                    StoredQuoted::Text(text) => Quoted::Text(text),
                    StoredQuoted::Mention(who) => Quoted::Mention(Mentioned::from(who)),
                })
                .collect(),
        }
    }
}

/// Someone a piece mentions, as a reader of it.
#[derive(Serialize, Deserialize)]
enum StoredMentionedReader {
    Account(String),
    AccountAsGuest {
        account: String,
        subject: StoredSharedSubject,
    },
    Guest(String),
}

#[derive(Serialize, Deserialize)]
enum StoredSharedSubject {
    ReadingCopy(String),
}

impl From<&SharedSubject> for StoredSharedSubject {
    fn from(subject: &SharedSubject) -> Self {
        match subject {
            SharedSubject::ReadingCopy(copy) => Self::ReadingCopy(copy.to_string()),
        }
    }
}

impl From<StoredSharedSubject> for SharedSubject {
    fn from(stored: StoredSharedSubject) -> Self {
        match stored {
            StoredSharedSubject::ReadingCopy(copy) => {
                Self::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
            }
        }
    }
}

impl From<&MentionedReader> for StoredMentionedReader {
    fn from(reader: &MentionedReader) -> Self {
        match reader {
            MentionedReader::Account(account) => Self::Account(account.to_string()),
            MentionedReader::AccountAsGuest { account, subject } => Self::AccountAsGuest {
                account: account.to_string(),
                subject: StoredSharedSubject::from(subject),
            },
            MentionedReader::Guest(guest) => Self::Guest(guest.to_string()),
        }
    }
}

impl From<StoredMentionedReader> for MentionedReader {
    fn from(stored: StoredMentionedReader) -> Self {
        match stored {
            StoredMentionedReader::Account(account) => {
                Self::Account(AccountId::from(account.as_str()))
            }
            StoredMentionedReader::AccountAsGuest { account, subject } => Self::AccountAsGuest {
                account: AccountId::from(account.as_str()),
                subject: SharedSubject::from(subject),
            },
            StoredMentionedReader::Guest(guest) => Self::Guest(GuestId::from(guest.as_str())),
        }
    }
}

#[derive(Serialize, Deserialize)]
enum StoredMentioned {
    Account(String),
    Guest(String),
}

impl From<&Mentioned> for StoredMentioned {
    fn from(mentioned: &Mentioned) -> Self {
        match mentioned {
            Mentioned::Account(account) => Self::Account(account.to_string()),
            Mentioned::Guest(guest) => Self::Guest(guest.to_string()),
        }
    }
}

impl From<StoredMentioned> for Mentioned {
    fn from(stored: StoredMentioned) -> Self {
        match stored {
            StoredMentioned::Account(account) => Self::Account(AccountId::from(account.as_str())),
            StoredMentioned::Guest(guest) => Self::Guest(GuestId::from(guest.as_str())),
        }
    }
}

#[derive(Serialize, Deserialize)]
enum StoredAgent {
    System,
    Local,
    Account(String),
    Guest(String),
}

pub fn codec() -> Codec<FeedbackEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredFeedbackEvent::from(event))
                .expect("a stored feedback event is plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredFeedbackEvent>(body)
                .ok()
                .and_then(|stored| FeedbackEvent::try_from(stored).ok())
        },
    }
}

/// Something the store holds that no longer reads back as an event.
#[derive(Debug)]
struct Unreadable;

fn moment(written: &str) -> Result<OffsetDateTime, Unreadable> {
    text::read(written).ok_or(Unreadable)
}

fn maybe_moment(written: Option<&str>) -> Result<Option<OffsetDateTime>, Unreadable> {
    written.map(moment).transpose()
}

impl From<&About> for StoredAbout {
    fn from(about: &About) -> Self {
        match about {
            About::ReadingCopy {
                reading_copy,
                place,
            } => Self::ReadingCopy {
                reading_copy: reading_copy.to_string(),
                place: StoredPlace::from(place),
            },
            About::Feedback { feedback } => Self::Feedback {
                feedback: feedback.to_string(),
            },
        }
    }
}

impl TryFrom<StoredAbout> for About {
    type Error = Unreadable;

    fn try_from(stored: StoredAbout) -> Result<Self, Unreadable> {
        Ok(match stored {
            StoredAbout::ReadingCopy {
                reading_copy,
                place,
            } => Self::ReadingCopy {
                reading_copy: ReadingCopyLink::from(reading_copy),
                place: ReadingCopyPlace::from(place),
            },
            StoredAbout::Feedback { feedback } => Self::Feedback {
                feedback: FeedbackId::from_str(&feedback).map_err(|_| Unreadable)?,
            },
        })
    }
}

impl From<&ReadingCopyPlace> for StoredPlace {
    fn from(place: &ReadingCopyPlace) -> Self {
        match place {
            ReadingCopyPlace::Passage {
                scene,
                block_path,
                from,
                to,
                quote,
            } => Self::Passage {
                scene: scene.to_string(),
                block_path: block_path.indices().to_vec(),
                from: *from,
                to: *to,
                quote: quote.clone(),
            },
            ReadingCopyPlace::Scene(scene) => Self::Scene(scene.to_string()),
            ReadingCopyPlace::Section(section) => Self::Section(section.to_string()),
            ReadingCopyPlace::Whole => Self::Whole,
        }
    }
}

impl From<StoredPlace> for ReadingCopyPlace {
    fn from(stored: StoredPlace) -> Self {
        match stored {
            StoredPlace::Passage {
                scene,
                block_path,
                from,
                to,
                quote,
            } => Self::Passage {
                scene: SceneLink::from(scene),
                block_path: BlockPath::new(block_path),
                from,
                to,
                quote,
            },
            StoredPlace::Scene(scene) => Self::Scene(SceneLink::from(scene)),
            StoredPlace::Section(section) => Self::Section(SectionLink::from(section)),
            StoredPlace::Whole => Self::Whole,
        }
    }
}

fn stored_comment(comment: &Comment) -> Vec<StoredBlock> {
    comment.blocks().iter().map(StoredBlock::from).collect()
}

/// A comment kept, read back under the rules a comment holds to now; one that broke them no longer reads back.
fn comment_of(stored: Vec<StoredBlock>) -> Result<Comment, Unreadable> {
    Comment::new(stored.into_iter().map(CommentBlock::from).collect()).map_err(|_| Unreadable)
}

impl From<&CommentBlock> for StoredBlock {
    fn from(block: &CommentBlock) -> Self {
        match block {
            CommentBlock::Paragraph(runs) => {
                Self::Paragraph(runs.iter().map(StoredRun::from).collect())
            }
            CommentBlock::List { ordered, items } => Self::List {
                ordered: *ordered,
                items: items
                    .iter()
                    .map(|item| item.iter().map(StoredRun::from).collect())
                    .collect(),
            },
            CommentBlock::Quote(runs) => Self::Quote(runs.iter().map(StoredRun::from).collect()),
        }
    }
}

impl From<StoredBlock> for CommentBlock {
    fn from(stored: StoredBlock) -> Self {
        match stored {
            StoredBlock::Paragraph(runs) => {
                Self::Paragraph(runs.into_iter().map(CommentRun::from).collect())
            }
            StoredBlock::List { ordered, items } => Self::List {
                ordered,
                items: items
                    .into_iter()
                    .map(|item| item.into_iter().map(CommentRun::from).collect())
                    .collect(),
            },
            StoredBlock::Quote(runs) => {
                Self::Quote(runs.into_iter().map(CommentRun::from).collect())
            }
        }
    }
}

impl From<&CommentRun> for StoredRun {
    fn from(run: &CommentRun) -> Self {
        match run {
            CommentRun::Text {
                text,
                emphasis,
                strong,
                link,
            } => Self::Text {
                text: text.clone(),
                emphasis: *emphasis,
                strong: *strong,
                link: link.clone(),
            },
            CommentRun::Break => Self::Break,
            CommentRun::Mention { who } => Self::Mention {
                who: StoredMentioned::from(who),
            },
        }
    }
}

impl From<StoredRun> for CommentRun {
    fn from(stored: StoredRun) -> Self {
        match stored {
            StoredRun::Text {
                text,
                emphasis,
                strong,
                link,
            } => Self::Text {
                text,
                emphasis,
                strong,
                link,
            },
            StoredRun::Break => Self::Break,
            StoredRun::Mention { who } => Self::Mention {
                who: Mentioned::from(who),
            },
        }
    }
}

impl From<&Agent> for StoredAgent {
    fn from(agent: &Agent) -> Self {
        match agent {
            Agent::System => Self::System,
            Agent::Local => Self::Local,
            Agent::Account(account) => Self::Account(account.to_string()),
            Agent::Guest(guest) => Self::Guest(guest.to_string()),
        }
    }
}

impl From<StoredAgent> for Agent {
    fn from(stored: StoredAgent) -> Self {
        match stored {
            StoredAgent::System => Self::System,
            StoredAgent::Local => Self::Local,
            StoredAgent::Account(account) => Self::Account(AccountId::from(account)),
            StoredAgent::Guest(guest) => Self::Guest(GuestId::from(guest)),
        }
    }
}

impl From<&FeedbackEvent> for StoredFeedbackEvent {
    fn from(event: &FeedbackEvent) -> Self {
        match event {
            FeedbackEvent::Drafted {
                project,
                about,
                kind,
                comment,
            } => Self::Drafted {
                project: project.to_string(),
                about: StoredAbout::from(about),
                kind: StoredKind::from(*kind),
                comment: stored_comment(comment),
            },
            FeedbackEvent::Reworded(comment) => Self::Reworded {
                comment: stored_comment(comment),
            },
            FeedbackEvent::Submitted { submission } => Self::Submitted {
                submission: submission.as_ref().map(|submission| StoredSubmission {
                    id: submission.id.to_string(),
                    subject: StoredSubject::from(&submission.subject),
                    comments: submission.comments,
                    remarks: submission.remarks,
                    watchers: submission
                        .watchers
                        .iter()
                        .map(StoredWatcher::from)
                        .collect(),
                    by_a_guest: submission
                        .by_a_guest
                        .as_ref()
                        .map(|giver| StoredGuestGiver {
                            name: giver.name.clone(),
                        }),
                }),
            },
            FeedbackEvent::MarkedDone => Self::MarkedDone,
            FeedbackEvent::MarkedNotDone => Self::MarkedNotDone,
            FeedbackEvent::Deleted => Self::Deleted,
            FeedbackEvent::Erased => Self::Erased,
            FeedbackEvent::Mentioned { readers, quote } => Self::Mentioned {
                readers: readers.iter().map(StoredMentionedReader::from).collect(),
                quote: StoredQuote::from(quote),
            },
            FeedbackEvent::Snapshotted {
                project,
                about,
                kind,
                comment,
                written_by,
                written_at,
                submitted_at,
                edited,
                done,
                deleted,
                erased,
            } => Self::Snapshotted {
                project: project.to_string(),
                about: about.as_ref().map(StoredAbout::from),
                kind: StoredKind::from(*kind),
                comment: comment.as_ref().map(stored_comment),
                written_by: StoredAgent::from(written_by),
                written_at: text::to_text(*written_at),
                submitted_at: submitted_at.map(text::to_text),
                edited: *edited,
                done: *done,
                deleted: *deleted,
                erased: *erased,
            },
        }
    }
}

impl TryFrom<StoredFeedbackEvent> for FeedbackEvent {
    type Error = Unreadable;

    fn try_from(stored: StoredFeedbackEvent) -> Result<Self, Unreadable> {
        Ok(match stored {
            StoredFeedbackEvent::Drafted {
                project,
                about,
                kind,
                comment,
            } => Self::Drafted {
                project: ProjectLink::from(project),
                about: About::try_from(about)?,
                kind: FeedbackKind::from(kind),
                comment: comment_of(comment)?,
            },
            StoredFeedbackEvent::Reworded { comment } => Self::Reworded(comment_of(comment)?),
            StoredFeedbackEvent::Submitted { submission } => Self::Submitted {
                submission: submission
                    .map(|submission| {
                        Ok::<_, Unreadable>(Submission {
                            id: SubmissionId::from_str(&submission.id).map_err(|_| Unreadable)?,
                            subject: Subject::try_from(submission.subject)
                                .map_err(|_| Unreadable)?,
                            comments: submission.comments,
                            remarks: submission.remarks,
                            watchers: submission.watchers.into_iter().map(Watcher::from).collect(),
                            by_a_guest: submission
                                .by_a_guest
                                .map(|giver| GuestGiver { name: giver.name }),
                        })
                    })
                    .transpose()?,
            },
            StoredFeedbackEvent::MarkedDone => Self::MarkedDone,
            StoredFeedbackEvent::MarkedNotDone => Self::MarkedNotDone,
            StoredFeedbackEvent::Deleted => Self::Deleted,
            StoredFeedbackEvent::Erased => Self::Erased,
            StoredFeedbackEvent::Mentioned { readers, quote } => Self::Mentioned {
                readers: readers.into_iter().map(MentionedReader::from).collect(),
                quote: Quote::from(quote),
            },
            StoredFeedbackEvent::Snapshotted {
                project,
                about,
                kind,
                comment,
                written_by,
                written_at,
                submitted_at,
                edited,
                done,
                deleted,
                erased,
            } => Self::Snapshotted {
                project: ProjectLink::from(project),
                about: about.map(About::try_from).transpose()?,
                kind: FeedbackKind::from(kind),
                comment: comment.map(comment_of).transpose()?,
                written_by: Agent::from(written_by),
                written_at: moment(&written_at)?,
                submitted_at: maybe_moment(submitted_at.as_deref())?,
                edited,
                done,
                deleted,
                erased,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;

    const AT: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    /// A comment of every kind of block and run: a paragraph with emphasis, strength, a link and a break, and a list.
    fn a_comment() -> Comment {
        let said =
            |text: &str, emphasis: bool, strong: bool, link: Option<&str>| CommentRun::Text {
                text: text.to_owned(),
                emphasis,
                strong,
                link: link.map(str::to_owned),
            };

        Comment::new(vec![
            CommentBlock::Paragraph(vec![
                CommentRun::Mention {
                    who: Mentioned::Account(AccountId::from("account_bea")),
                },
                said(" thinks so too.", false, false, None),
                CommentRun::Mention {
                    who: Mentioned::Guest(GuestId::from("guest_priya")),
                },
            ]),
            CommentBlock::Quote(vec![
                said("Bea: ", false, true, None),
                said("Lovely.", true, false, None),
            ]),
            CommentBlock::Paragraph(vec![
                said("Which ", false, false, None),
                said("boats", true, true, Some("https://example.org/boats")),
                CommentRun::Break,
                said("?", false, false, None),
            ]),
            CommentBlock::List {
                ordered: true,
                items: vec![
                    vec![said("one", false, false, None)],
                    vec![said("two", false, true, None)],
                ],
            },
        ])
        .expect("a plain comment is fine")
    }

    fn in_the_copy(place: ReadingCopyPlace) -> About {
        About::ReadingCopy {
            reading_copy: ReadingCopyLink::from("copy_loom"),
            place,
        }
    }

    fn kept_and_read_back(event: &FeedbackEvent) -> Option<FeedbackEvent> {
        let codec = codec();

        (codec.event)((codec.body)(event))
    }

    #[test]
    fn every_event_reads_back_as_it_was_kept() {
        // given: every kind of event, drafts on every kind of place, and a snapshot by each kind of agent
        let mut every = vec![
            FeedbackEvent::Reworded(a_comment()),
            FeedbackEvent::Submitted { submission: None },
            FeedbackEvent::Submitted {
                submission: Some(Submission {
                    id: SubmissionId::generate(time::OffsetDateTime::UNIX_EPOCH),
                    subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
                    comments: 1,
                    remarks: 2,
                    watchers: vec![
                        Watcher::Account(AccountId::from("account_otto")),
                        Watcher::AccountAsGuest {
                            account: AccountId::from("account_marta"),
                            subject: SharedSubject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
                        },
                    ],
                    by_a_guest: Some(GuestGiver {
                        name: Some("Priya".to_owned()),
                    }),
                }),
            },
            FeedbackEvent::MarkedDone,
            FeedbackEvent::MarkedNotDone,
            FeedbackEvent::Deleted,
            FeedbackEvent::Erased,
            FeedbackEvent::Mentioned {
                readers: vec![
                    MentionedReader::Account(AccountId::from("account_bea")),
                    MentionedReader::AccountAsGuest {
                        account: AccountId::from("account_marta"),
                        subject: SharedSubject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
                    },
                    MentionedReader::Guest(GuestId::from("guest_priya")),
                ],
                quote: Quote {
                    passage: Some("boats".to_owned()),
                    said: vec![
                        Quoted::Mention(Mentioned::Account(AccountId::from("account_bea"))),
                        Quoted::Text(" and ".to_owned()),
                        Quoted::Mention(Mentioned::Guest(GuestId::from("guest_priya"))),
                    ],
                },
            },
        ];
        for place in [
            ReadingCopyPlace::Passage {
                scene: SceneLink::from("scene_harbour"),
                block_path: BlockPath::new(vec![2, 0, 1]),
                from: 4,
                to: 9,
                quote: "boats".to_owned(),
            },
            ReadingCopyPlace::Scene(SceneLink::from("scene_harbour")),
            ReadingCopyPlace::Section(SectionLink::from("section_morning")),
            ReadingCopyPlace::Whole,
        ] {
            every.push(FeedbackEvent::Drafted {
                project: ProjectLink::from("project_loom"),
                about: in_the_copy(place),
                kind: FeedbackKind::Remark,
                comment: a_comment(),
            });
        }
        for (written_by, submitted_at) in [
            (Agent::System, None),
            (Agent::Local, Some(AT + Duration::minutes(5))),
            (Agent::Account(AccountId::from("account_ada")), Some(AT)),
            (Agent::Guest(GuestId::from("guest_priya")), Some(AT)),
        ] {
            every.push(FeedbackEvent::Snapshotted {
                project: ProjectLink::from("project_loom"),
                about: Some(in_the_copy(ReadingCopyPlace::Whole)),
                kind: FeedbackKind::Remark,
                comment: Some(a_comment()),
                written_by,
                written_at: AT + Duration::seconds(7),
                submitted_at,
                edited: true,
                done: true,
                deleted: false,
                erased: false,
            });
        }

        // and: a reply, drafted on its root and in a snapshot
        let reply = About::Feedback {
            feedback: FeedbackId::generate(time::OffsetDateTime::UNIX_EPOCH),
        };
        every.push(FeedbackEvent::Drafted {
            project: ProjectLink::from("project_loom"),
            about: reply.clone(),
            kind: FeedbackKind::Comment,
            comment: a_comment(),
        });
        every.push(FeedbackEvent::Snapshotted {
            project: ProjectLink::from("project_loom"),
            about: Some(reply),
            kind: FeedbackKind::Comment,
            comment: Some(a_comment()),
            written_by: Agent::Account(AccountId::from("account_bea")),
            written_at: AT,
            submitted_at: Some(AT),
            edited: false,
            done: false,
            deleted: false,
            erased: false,
        });

        // and: an erased piece's snapshot, which holds what it is about but no words and no writer
        every.push(FeedbackEvent::Snapshotted {
            project: ProjectLink::from("project_loom"),
            about: Some(in_the_copy(ReadingCopyPlace::Whole)),
            kind: FeedbackKind::Comment,
            comment: None,
            written_by: Agent::System,
            written_at: AT,
            submitted_at: Some(AT),
            edited: false,
            done: true,
            deleted: false,
            erased: true,
        });

        // and: a deleted piece's snapshot, which holds no words
        every.push(FeedbackEvent::Snapshotted {
            project: ProjectLink::from("project_loom"),
            about: None,
            kind: FeedbackKind::Comment,
            comment: None,
            written_by: Agent::Account(AccountId::from("account_ada")),
            written_at: AT,
            submitted_at: Some(AT),
            edited: false,
            done: false,
            deleted: true,
            erased: false,
        });

        // expect: each reads back as it was kept
        for event in every {
            assert_eq!(
                kept_and_read_back(&event).as_ref(),
                Some(&event),
                "{event:?}"
            );
        }
    }

    #[test]
    fn a_piece_kept_before_it_had_a_kind_reads_back_as_a_comment() {
        // given: a drafting kept as it was before pieces had a kind
        let drafted = FeedbackEvent::Drafted {
            project: ProjectLink::from("project_loom"),
            about: in_the_copy(ReadingCopyPlace::Whole),
            kind: FeedbackKind::Comment,
            comment: a_comment(),
        };
        let mut kept = serde_json::to_value(StoredFeedbackEvent::from(&drafted))
            .expect("a drafting is always kept");
        kept["Drafted"]
            .as_object_mut()
            .expect("a drafting is kept as an object")
            .remove("kind");

        // expect: it reads back as a comment
        assert_eq!((codec().event)(kept), Some(drafted));
    }

    #[test]
    fn a_comment_that_breaks_the_rules_no_longer_reads_back() {
        // given: a kept rewording whose comment says nothing
        let kept = serde_json::json!({ "Reworded": { "comment": [{ "Paragraph": [] }] } });

        // expect: it reads back as nothing, rather than as a blank comment
        assert_eq!((codec().event)(kept), None);
    }
}
