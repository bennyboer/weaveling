use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ContentsDTO {
    pub project: String,
    pub title: String,
    /// The language the work is written in, as a language tag, where the project's details name one.
    pub language: Option<String>,
    pub parts: Vec<PartDTO>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PartDTO {
    Section {
        section: String,
        depth: u8,
        title: String,
    },
    Scene {
        scene: String,
        blocks: Vec<BlockDTO>,
    },
}

pub const MADE: &str = "reading-copy.made";
pub const RENAMED: &str = "reading-copy.renamed";
pub const EXTENDED: &str = "reading-copy.extended";
pub const DELETED: &str = "reading-copy.deleted";
pub const EVERY_READING_COPY: &str = "reading-copy.#";

/// What happened to a reading copy, as other features and its own listeners hear it.
/// Its project is in the message's context.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum ReadingCopyEventDTO {
    #[serde(rename = "MADE")]
    Made {
        #[serde(rename = "copy_name")]
        name: String,
        extent: ExtentDTO,
        open_until: Option<String>,
        deleted_on: Option<String>,
        /// The assets it shows.
        #[serde(default)]
        assets: Vec<String>,
    },
    #[serde(rename = "RENAMED")]
    Renamed {
        #[serde(rename = "copy_name")]
        name: String,
    },
    #[serde(rename = "EXTENDED")]
    Extended {
        open_until: Option<String>,
        deleted_on: Option<String>,
    },
    #[serde(rename = "DELETED")]
    Deleted,
}

/// A reading copy as a project's members find it listed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ListedReadingCopyDTO {
    pub id: String,
    pub name: String,
    /// The name whoever made it signed up with; none once their account is deleted.
    pub maker: Option<String>,
    pub made_by_you: bool,
    pub made_at: String,
    pub extent: ExtentDTO,
    /// Until when it is open for reading and feedback; none for no end.
    pub open_until: Option<String>,
    /// When it is deleted for good; none to keep it.
    pub deleted_on: Option<String>,
    pub open: bool,
    /// Whether whoever asked may rename, extend or delete it: its maker, or an owner of the project.
    pub may_change: bool,
}

/// What a reading copy holds of the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExtentDTO {
    Book,
    Sections { count: u32 },
    Scenes { count: u32 },
}

/// Asks for a reading copy of the work as it is now, shared under a name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MakeReadingCopyRequest {
    pub project: String,
    pub name: String,
    pub shared: SharedDTO,
    /// Until when it is open for reading and feedback; none for no end.
    pub open_until: Option<String>,
    /// When it is deleted for good; none to keep it.
    pub deleted_on: Option<String>,
}

/// What of the work a reading copy is asked to hold: all of it, or a run of sections or of scenes from the first to the last.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SharedDTO {
    Book,
    Sections { first: String, last: String },
    Scenes { first: String, last: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RenameReadingCopyRequest {
    pub name: String,
}

/// A copy's times moved later: until when it is open, and when it is deleted; none for no end.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ExtendReadingCopyRequest {
    pub open_until: Option<String>,
    pub deleted_on: Option<String>,
}

/// One reading copy with what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ReadingCopyDTO {
    pub copy: ListedReadingCopyDTO,
    pub contents: ContentsDTO,
}

/// A change to the live book, told to whoever follows it.
/// Each carries the whole of the piece that changed, so a follower swaps it in for what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BookChangeDTO {
    /// A scene's text, as it now reads.
    Text {
        scene: String,
        blocks: Vec<BlockDTO>,
    },
    /// The book's sections in reading order, with the scenes each holds.
    Outline { sections: Vec<OutlinedSectionDTO> },
    /// The book's title.
    Title { title: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct OutlinedSectionDTO {
    pub section: String,
    pub depth: u8,
    pub title: String,
    pub scenes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BlockDTO {
    Paragraph {
        runs: Vec<RunDTO>,
    },
    Heading {
        level: u8,
        runs: Vec<RunDTO>,
    },
    Quote {
        blocks: Vec<BlockDTO>,
    },
    List {
        ordered: bool,
        items: Vec<Vec<BlockDTO>>,
    },
    Code {
        text: String,
    },
    Rule,
    Figure {
        asset: String,
        size: String,
        caption: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunDTO {
    Text { text: String, marks: MarksDTO },
    Break,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct MarksDTO {
    pub emphasis: bool,
    pub strong: bool,
    pub code: bool,
    pub link: Option<String>,
}

pub mod refused {
    pub const MOMENT_UNREADABLE: &str = "reading-copy-moment-unreadable";
    pub const NOT_YOURS: &str = "reading-copy-not-yours";
    pub const NAME_BLANK: &str = "reading-copy-name-blank";
    pub const NAME_CONTROL_CHARACTER: &str = "reading-copy-name-control-character";
    pub const NAME_TOO_LONG: &str = "reading-copy-name-too-long";
    pub const OUTSIDE_THE_WORK: &str = "reading-copy-outside-the-work";
    pub const OPEN_BEYOND_DELETION: &str = "reading-copy-open-beyond-deletion";
    pub const TIMES_EARLIER: &str = "reading-copy-times-earlier";

    pub const TOO_OFTEN: &str = "too-often";

    pub const LIMIT_REACHED: &str = limits::LIMIT_REACHED;

    pub const EVERY: [&str; 10] = [
        MOMENT_UNREADABLE,
        NOT_YOURS,
        NAME_BLANK,
        NAME_CONTROL_CHARACTER,
        NAME_TOO_LONG,
        OUTSIDE_THE_WORK,
        OPEN_BEYOND_DELETION,
        TIMES_EARLIER,
        TOO_OFTEN,
        LIMIT_REACHED,
    ];
}
