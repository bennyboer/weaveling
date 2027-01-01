use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// What a comment is about: the thing it is given on, and where in it.
/// Each kind of thing brings its own places, so a place always belongs to the kind it is in.
/// A reply is comments on another comment, sent at once rather than drafted;
/// on a reading copy threads are flat, so a reply to a reply is one to the piece that began the thread, its root.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AboutDTO {
    ReadingCopy {
        reading_copy: String,
        place: ReadingCopyPlaceDTO,
    },
    Comment {
        comment: String,
    },
    LiveWork {
        project: String,
        place: LiveWorkPlaceDTO,
    },
}

/// Where in the live work a comment is: on a passage of a scene, anchored by a mark in the scene's text
/// that holds only the comment's id, with the words it was on when written; on a scene; or on a section.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LiveWorkPlaceDTO {
    Passage { scene: String, quote: String },
    Scene { scene: String },
    Section { section: String },
}

pub const DRAFTED: &str = "comment.drafted";
pub const REWORDED: &str = "comment.reworded";
pub const SUBMITTED: &str = "comment.submitted";
pub const VISIBILITY_CHANGED: &str = "comment.visibility-changed";
pub const MARKED_DONE: &str = "comment.marked-done";
pub const MARKED_NOT_DONE: &str = "comment.marked-not-done";
/// A comment went into the project's trash, with what the trash lists it by.
pub const TRASHED: &str = "comment.trashed";
/// A comment came out of the trash, back where it was.
pub const RESTORED: &str = "comment.restored";
pub const DELETED: &str = "comment.deleted";
/// A piece's words and writer were taken away as its writer left; it keeps its place, its replies with it.
pub const ERASED: &str = "comment.erased";
/// Whom a piece newly mentions now that others see it, never whoever wrote it.
pub const MENTIONED: &str = "comment.mentioned";
pub const EVERY_COMMENT: &str = "comment.#";

/// What happened to a comment, as other features hear it. Its project is in the message's context.
/// What it is about is told once, when it is drafted. What it says is never told: it stays the comments feature's,
/// and only whoever may see it reads it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum CommentEventDTO {
    #[serde(rename = "DRAFTED")]
    Drafted { about: AboutDTO },
    #[serde(rename = "REWORDED")]
    Reworded,
    #[serde(rename = "SUBMITTED")]
    Submitted {
        #[serde(default)]
        submission: Option<SubmissionDTO>,
    },
    /// Who sees it changed; who that is now stays the comments feature's, as what it says does.
    #[serde(rename = "VISIBILITY_CHANGED")]
    VisibilityChanged,
    #[serde(rename = "MARKED_DONE")]
    MarkedDone,
    #[serde(rename = "MARKED_NOT_DONE")]
    MarkedNotDone,
    /// It went into the project's trash until the time told, in RFC 3339. What the trash lists it by goes with it:
    /// the start of what it said, what it was given on as `subjects=` names it (`reading_copy:<id>`, or for a reply
    /// `comment:<id>`, the comment it answers),
    /// how many replies wait with it, and whether its writer alone saw it, who alone finds it listed then.
    #[serde(rename = "TRASHED")]
    Trashed {
        until: String,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on: Option<String>,
        #[serde(default)]
        replies: u32,
        #[serde(default)]
        private: bool,
    },
    #[serde(rename = "RESTORED")]
    Restored,
    #[serde(rename = "DELETED")]
    Deleted,
    #[serde(rename = "ERASED")]
    Erased,
    /// Whom the piece newly mentions now that others see it, never whoever wrote it:
    /// accounts by their ids, and guests without one by theirs.
    /// The accounts among them that read it as guests, from outside the project, are told again,
    /// each with the subject shared with it.
    #[serde(rename = "MENTIONED")]
    Mentioned {
        accounts: Vec<String>,
        guests: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        accounts_as_guests: Vec<AccountAsGuestDTO>,
        /// What the mention quotes, for whoever mails it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quote: Option<QuoteDTO>,
    },
}

/// What a mention quotes: the passage its thread is on, if any, and what the comment said, cut short.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct QuoteDTO {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passage: Option<String>,
    pub said: Vec<QuotedDTO>,
}

/// A stretch of a comment quoted: its text, or an account or a guest it mentions, by their ids.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuotedDTO {
    Text(String),
    Account(String),
    Guest(String),
}

/// An account a piece mentions that reads it as a guest, from outside its project, and the subject shared with it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AccountAsGuestDTO {
    pub account: String,
    pub subject: SharedSubjectDTO,
}

/// What is shared with someone outside a project, where they read its comments: for now a reading copy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", content = "id", rename_all = "kebab-case")]
pub enum SharedSubjectDTO {
    ReadingCopy(String),
}

/// What whoever follows a project's comments live under `comments`, about `{ project }`, is told of a piece given there,
/// the frame being of the piece: that it changed, given, reworded or marked, or that it is gone,
/// on a subject named as `subjects=` names it (`reading_copy:c1`, or `comments:<id>` for a reply).
/// It never says what a piece says or where in its subject it is, and never tells of a draft;
/// whoever shows comments on that subject asks for the pieces changed (`GET /comments/pieces?ids=`), and lets go of those gone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GivenCommentChangeDTO {
    Changed { subject: String },
    Gone { subject: String },
}

/// Which comments are asked for, as `GET /comments/on`, `GET /comments/drafts` and `POST /comments/submitted` name it in their query:
///
/// `project=p&subjects=reading_copy:c1,reading_copy:c2&places=scene:a,scene:b,section:s&given_by=account:r`
///
/// Every parameter named narrows what the others leave: the comments in project `p`,
/// and on one of the subjects named, and at one of the places named, and given by one of the givers named.
/// The values inside one parameter are alternatives: on `c1` or on `c2`; at `a`, at `b` or at `s`.
/// A parameter left out does not narrow, and with none named the asking is refused as `comments-place-unnamed`.
///
/// A subject is what comments are given on as a whole, named as its kind and its id: `reading_copy:<id>`.
/// A place is where inside a subject, named the same way: in a reading copy's text `scene:<id>`,
/// holding the comments on the scene and on passages in it, or `section:<id>`, holding what is on the section itself.
/// So a section with everything in it is asked for as the section and its scenes: `places=section:s,scene:a,scene:b`.
/// A giver is whoever gave comments, named as its kind and its id too: `account:<id>`,
/// or `local` where this Weaveling instance keeps no accounts; `GET /comments/givers?project=` lists them.
/// A kind not known is refused as `comments-subject-unknown`, `comments-place-unknown` or `comments-giver-unknown`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AskedDTO {
    pub project: Option<String>,
    pub subjects: Vec<SubjectDTO>,
    pub places: Vec<PlaceDTO>,
    pub given_by: Vec<GiverDTO>,
}

/// A subject named in `subjects=`: a reading copy, a comment, whose thread of replies is asked for alone,
/// or a project's live work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubjectDTO {
    ReadingCopy(String),
    Comment(String),
    LiveWork(String),
}

/// A place named in `places=`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceDTO {
    Scene(String),
    Section(String),
}

/// A giver named in `given_by=`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GiverDTO {
    Local,
    Account(String),
    Guest(String),
}

/// Whoever gave comments in a project, as `GET /comments/givers?project=` lists them, in the order they first submitted any:
/// how `given_by=` names them, whether it is the asker, and their name where it is known.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ListedGiverDTO {
    pub giver: String,
    pub by_you: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A subject, place or giver whose kind is not known; it holds what was named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownKind(pub String);

impl fmt::Display for SubjectDTO {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadingCopy(id) => write!(f, "reading_copy:{id}"),
            Self::Comment(id) => write!(f, "comment:{id}"),
            Self::LiveWork(id) => write!(f, "live_work:{id}"),
        }
    }
}

impl fmt::Display for PlaceDTO {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scene(id) => write!(f, "scene:{id}"),
            Self::Section(id) => write!(f, "section:{id}"),
        }
    }
}

impl fmt::Display for GiverDTO {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Local => f.write_str("local"),
            Self::Account(id) => write!(f, "account:{id}"),
            Self::Guest(id) => write!(f, "guest:{id}"),
        }
    }
}

impl GiverDTO {
    /// The givers named in `given_by=`, parted by commas.
    pub fn listed(named: &str) -> Result<Vec<Self>, UnknownKind> {
        named
            .split(',')
            .filter(|one| !one.is_empty())
            .map(|one| match one {
                "local" => Ok(Self::Local),
                _ => match one.split_once(':') {
                    Some(("account", id)) => Ok(Self::Account(id.to_owned())),
                    Some(("guest", id)) => Ok(Self::Guest(id.to_owned())),
                    _ => Err(UnknownKind(one.to_owned())),
                },
            })
            .collect()
    }
}

impl SubjectDTO {
    /// The subjects named in `subjects=`, parted by commas.
    pub fn listed(named: &str) -> Result<Vec<Self>, UnknownKind> {
        listed(named, |kind, id| match kind {
            "reading_copy" => Some(Self::ReadingCopy(id.to_owned())),
            "comment" => Some(Self::Comment(id.to_owned())),
            "live_work" => Some(Self::LiveWork(id.to_owned())),
            _ => None,
        })
    }
}

impl PlaceDTO {
    /// The places named in `places=`, parted by commas.
    pub fn listed(named: &str) -> Result<Vec<Self>, UnknownKind> {
        listed(named, |kind, id| match kind {
            "scene" => Some(Self::Scene(id.to_owned())),
            "section" => Some(Self::Section(id.to_owned())),
            _ => None,
        })
    }
}

fn listed<T>(named: &str, read: impl Fn(&str, &str) -> Option<T>) -> Result<Vec<T>, UnknownKind> {
    named
        .split(',')
        .filter(|one| !one.is_empty())
        .map(|one| {
            one.split_once(':')
                .and_then(|(kind, id)| read(kind, id))
                .ok_or_else(|| UnknownKind(one.to_owned()))
        })
        .collect()
}

impl AskedDTO {
    /// The query it is asked with, without the leading `?`; the ids are as safe in a query as they are given.
    pub fn to_query(&self) -> String {
        fn joined<T: ToString>(named: &str, listed: &[T]) -> Option<String> {
            (!listed.is_empty()).then(|| {
                let values: Vec<String> = listed.iter().map(ToString::to_string).collect();
                format!("{named}={}", values.join(","))
            })
        }

        [
            self.project
                .as_ref()
                .map(|project| format!("project={project}")),
            joined("subjects", &self.subjects),
            joined("places", &self.places),
            joined("given_by", &self.given_by),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("&")
    }

    /// Whether anything at all is named, as asking for nothing in particular is not asking.
    pub fn names_anything(&self) -> bool {
        self != &Self::default()
    }
}

/// In which order `GET /comments/on?order=` lists comments submitted, by when it was submitted; oldest first unless asked.
pub mod order {
    pub const OLDEST: &str = "oldest";
    pub const NEWEST: &str = "newest";
}

/// Who sees the comments `GET /comments/on?seen_by=` asks for: every reader of its copy, or the members.
pub mod seen_by {
    pub const READERS: &str = "readers";
    pub const MEMBERS: &str = "members";
    pub const PRIVATE: &str = "private";
}

/// What comments given are, as `GET /comments/on?status=` asks for it.
pub mod status {
    pub const PENDING: &str = "pending";
    pub const DONE: &str = "done";
}

/// Where in a reading copy a comment is.
/// A passage lies within one block: the scene, the path to the block in it,
/// a stretch of its text as offsets in characters, and the text itself, so the passage is shown without the copy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadingCopyPlaceDTO {
    Passage {
        scene: String,
        /// The indices that lead from the scene down to the block: its place among the scene's blocks,
        /// then inside a quote its place among the quote's blocks, inside a list the item's place and its place in the item.
        block_path: Vec<u32>,
        from: u32,
        to: u32,
        quote: String,
    },
    Scene {
        scene: String,
    },
    Section {
        section: String,
    },
    Whole,
}

/// What someone says in a comment: paragraphs, lists and quotes of text, in italics, in bold or linked.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommentBlockDTO {
    Paragraph {
        runs: Vec<CommentRunDTO>,
    },
    /// A list, each item one line of runs.
    List {
        ordered: bool,
        items: Vec<Vec<CommentRunDTO>>,
    },
    /// A line quoted, as a reply quotes what it answers.
    Quote {
        runs: Vec<CommentRunDTO>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommentRunDTO {
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "is_unset")]
        emphasis: bool,
        #[serde(default, skip_serializing_if = "is_unset")]
        strong: bool,
        /// A page on the web or an address to mail.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
    },
    Break,
    /// Someone mentioned, as [`MentionedDTO`] tells who; answered with the name they go by now, none once they are
    /// gone, and whether they are still in the project, so whoever reads it may find them there.
    Mention {
        #[serde(flatten)]
        who: MentionedDTO,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "is_unset")]
        in_project: bool,
    },
}

/// Who is mentioned: an account, by its id, or a guest without one, by theirs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum MentionedDTO {
    Account { account: String },
    Guest { guest: String },
}

/// Someone comments may mention, as `GET /comments/mentionable` lists them: an account, or a guest without one,
/// with the name they go by.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MentionableDTO {
    #[serde(flatten)]
    pub who: MentionedDTO,
    pub name: String,
}

/// Whom comments in a project may mention: whoever may read it, and on a subject in it,
/// named as `subjects=` names them, whoever its comments may mention besides.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MentionableQuery {
    pub project: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
}

fn is_unset(set: &bool) -> bool {
    !set
}

/// Who sees a comment: the members of the project, or every reader of the reading copy it is on, guests too,
/// which only an owner or an author writes for, or its writer alone. A reply is seen as the piece it replies to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VisibilityDTO {
    #[default]
    Members,
    Readers,
    Private,
}

/// A comment, as whoever may see it finds it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct CommentDTO {
    pub id: String,
    pub about: AboutDTO,
    #[serde(default)]
    pub visibility: VisibilityDTO,
    pub text: Vec<CommentBlockDTO>,
    /// Whether it is still a draft, which only whoever wrote it sees.
    pub draft: bool,
    pub by_you: bool,
    /// Who wrote it, by name, where that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written_by: Option<String>,
    /// Whether whoever wrote it is a guest, rather than an account.
    #[serde(default, skip_serializing_if = "is_unset")]
    pub by_a_guest: bool,
    pub written_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitted_at: Option<String>,
    /// Whether what it says was changed after it was submitted.
    #[serde(default, skip_serializing_if = "is_unset")]
    pub edited: bool,
    /// Whether the authors marked it done.
    #[serde(default, skip_serializing_if = "is_unset")]
    pub done: bool,
    /// How many replies it has; a reply has none, as threads are flat.
    #[serde(default, skip_serializing_if = "is_none_replied")]
    pub replies: u32,
    /// Whether its words were erased as its writer left, asking for their comments to go;
    /// it keeps its place, so the replies on it still read, but says nothing and names nobody.
    #[serde(default, skip_serializing_if = "is_unset")]
    pub erased: bool,
    /// Whether anyone but its writer replied to it, so who sees it stays as it is.
    #[serde(default, skip_serializing_if = "is_unset")]
    pub replied_to_by_others: bool,
    /// Whether it lies in the project's trash, listed only to keep the place of its replies:
    /// it says nothing and names nobody, as an erased one, until it is restored.
    #[serde(default, skip_serializing_if = "is_unset")]
    pub in_the_trash: bool,
}

fn is_none_replied(replies: &u32) -> bool {
    *replies == 0
}

/// How many comments one subject holds, as the asker counts it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct CommentCountDTO {
    pub id: String,
    /// The comments submitted, done or not; on a comment, its replies.
    #[serde(default)]
    pub submitted: u32,
    /// The comments submitted and not done yet.
    pub not_done: u32,
    /// The asker's own drafts on it.
    pub your_drafts: u32,
}

/// How many comments given are not done yet in a project, in every copy of it:
/// on each scene, on it or a passage in it, and on each section itself, by their ids. What has none is left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct PendingDTO {
    pub scenes: BTreeMap<String, u32>,
    pub sections: BTreeMap<String, u32>,
    /// All of it, on a whole copy too, which lies on no scene and no section.
    pub total: u32,
}

/// The most subjects `GET /comments/counts` counts, and the most scenes `GET /comments/on` looks on, at once;
/// `GET /comments/on` lists no more pieces at once either, whether or not it is asked for a `limit=`.
pub const COUNTED_AT_ONCE: usize = 100;

/// A draft begun, as `POST /comments` takes it: a comment for the members or for the readers, or a reply, which is always for the members.
/// A request naming no kind begins a comment. A draft on a reading copy made a moment ago, which the comments
/// has not heard of yet, is taken at once and listed among your drafts once the copy is heard of, where it fits the copy;
/// one that does not, or whose copy is not heard of within an hour, is dropped.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct DraftCommentRequest {
    pub about: AboutDTO,
    #[serde(default)]
    pub visibility: VisibilityDTO,
    pub text: Vec<CommentBlockDTO>,
}

pub const WATCHED: &str = "comments-watches.watched";
pub const STOPPED_WATCHING: &str = "comments-watches.stopped-watching";

/// The submission a piece was submitted in, told on each of its pieces, so whoever watches its subject is told once:
/// its id, the subject it was given on, as `subjects=` names it, how many comments it held there,
/// the watchers to tell, and whoever gave it, where they are a guest to its project.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SubmissionDTO {
    pub id: String,
    pub subject: String,
    pub comments: u32,
    pub watchers: Vec<WatcherDTO>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_a_guest: Option<GuestGiverDTO>,
}

/// Who watches a subject, to be told of comments given on it: an account, by its id;
/// for an account outside the project, the subject shared with it, where it reads what was given.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum WatcherDTO {
    Account {
        account: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        as_guest_in: Option<SharedSubjectDTO>,
    },
}

/// Whoever gave a submission as a guest to its project: a guest without an account by the name they went by
/// as they gave it, where it is known; an account outside the project by none, as the message's agent names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuestGiverDTO {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// What an account started or stopped watching, as heard from its watches, named by the account's id.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum WatchesEventDTO {
    #[serde(rename = "WATCHED")]
    Watched { subject: String },
    #[serde(rename = "STOPPED_WATCHING")]
    StoppedWatching { subject: String },
}

/// Whether you watch a subject, so you are told of comments given on it, as `GET /comments/watching?subject=` answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct WatchingDTO {
    pub watching: bool,
}

/// The drafts to submit together, by their ids, as the client shows them; at most `COUNTED_AT_ONCE`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SubmitDraftsRequest {
    pub drafts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RewriteCommentRequest {
    pub text: Vec<CommentBlockDTO>,
}

/// Who is to see a comment from now on, as its writer changes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ChangeVisibilityRequest {
    pub visibility: VisibilityDTO,
}

pub mod refused {
    pub const COMMENT_BLANK: &str = "comment-text-blank";
    pub const COMMENT_CONTROL_CHARACTER: &str = "comment-text-control-character";
    pub const COMMENT_TOO_LONG: &str = "comment-text-too-long";
    pub const COMMENT_LINK_UNSAFE: &str = "comment-text-link-unsafe";
    pub const PASSAGE_EMPTY: &str = "comment-passage-empty";
    pub const PASSAGE_TOO_LONG: &str = "comment-passage-too-long";
    pub const PASSAGE_TOO_DEEP: &str = "comment-passage-too-deep";
    pub const COMMENT_LINK_TOO_LONG: &str = "comment-text-link-too-long";
    pub const COMMENT_TOO_MANY_MENTIONS: &str = "comment-text-too-many-mentions";
    pub const NOT_YOURS: &str = "comment-not-yours";
    pub const TOO_MANY_COUNTED: &str = "comment-too-many-counted";
    pub const PLACE_UNNAMED: &str = "comment-place-unnamed";
    pub const STATUS_UNKNOWN: &str = "comment-status-unknown";
    pub const SEEN_BY_UNKNOWN: &str = "comment-seen-by-unknown";
    pub const WITHIN_NO_PROJECT: &str = "comment-within-no-project";
    pub const ORDER_UNKNOWN: &str = "comment-order-unknown";
    pub const SUBJECT_UNKNOWN: &str = "comment-subject-unknown";
    pub const PLACE_UNKNOWN: &str = "comment-place-unknown";
    pub const GIVER_UNKNOWN: &str = "comment-giver-unknown";
    pub const READING_COPY_CLOSED: &str = "comment-reading-copy-closed";
    /// The reading copy is not known to the comments, and will not be: it was deleted, or a guest asks of one
    /// not heard of yet. An account's draft on a copy not heard of yet is taken, and waits on the copy.
    pub const READING_COPY_UNKNOWN: &str = "comment-reading-copy-unknown";
    pub const MARKED_BY_AUTHORS: &str = "comment-marked-by-authors";
    /// Only the authors and owners of a project leave comments for the readers on its reading copies.
    pub const FOR_THE_READERS_BY_AUTHORS: &str = "comment-for-the-readers-by-authors";
    pub const ONLY_ME_BY_MEMBERS: &str = "comment-only-me-by-members";
    pub const NO_READERS_THERE: &str = "comment-no-readers-there";
    /// Being done stays with the comment a reply answers; the reply itself is never marked.
    pub const REPLY_NOT_MARKED: &str = "comment-reply-not-marked";
    /// Someone else replied to the comment, so who sees it stays as it is.
    pub const REPLIED_TO_BY_OTHERS: &str = "comment-replied-to-by-others";
    /// A reply is seen as the comment it replies to, and changes only with it.
    pub const REPLY_FOLLOWS_ITS_THREAD: &str = "comment-reply-follows-its-thread";
    /// Someone mentioned who may not read the project.
    pub const MENTION_UNKNOWN: &str = "comment-mention-unknown";

    pub const TOO_OFTEN: &str = "too-often";

    pub const LIMIT_REACHED: &str = limits::LIMIT_REACHED;

    pub const EVERY: [&str; 31] = [
        COMMENT_BLANK,
        COMMENT_CONTROL_CHARACTER,
        COMMENT_TOO_LONG,
        COMMENT_LINK_UNSAFE,
        PASSAGE_EMPTY,
        PASSAGE_TOO_LONG,
        PASSAGE_TOO_DEEP,
        COMMENT_LINK_TOO_LONG,
        COMMENT_TOO_MANY_MENTIONS,
        NOT_YOURS,
        TOO_MANY_COUNTED,
        PLACE_UNNAMED,
        STATUS_UNKNOWN,
        SEEN_BY_UNKNOWN,
        WITHIN_NO_PROJECT,
        ORDER_UNKNOWN,
        SUBJECT_UNKNOWN,
        PLACE_UNKNOWN,
        GIVER_UNKNOWN,
        READING_COPY_CLOSED,
        READING_COPY_UNKNOWN,
        MARKED_BY_AUTHORS,
        FOR_THE_READERS_BY_AUTHORS,
        ONLY_ME_BY_MEMBERS,
        NO_READERS_THERE,
        REPLY_NOT_MARKED,
        REPLIED_TO_BY_OTHERS,
        REPLY_FOLLOWS_ITS_THREAD,
        MENTION_UNKNOWN,
        TOO_OFTEN,
        LIMIT_REACHED,
    ];
}
