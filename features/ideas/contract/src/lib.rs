use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct CaptureIdeaRequest {
    pub project: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RetitleIdeaRequest {
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct IdeaDTO {
    pub id: String,
    pub version: u64,
    pub project: String,
    pub title: String,
}

/// A page of a project's ideas, as many as one page holds, and where the next page starts, if there is one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct IdeaPageDTO {
    pub ideas: Vec<IdeaDTO>,
    pub next: Option<String>,
}

pub const CAPTURED: &str = "idea.captured";
pub const RETITLED: &str = "idea.retitled";
pub const DISCARDED: &str = "idea.discarded";
pub const TRASHED: &str = "idea.trashed";
pub const RESTORED: &str = "idea.restored";
pub const EVERY_IDEA: &str = "idea.#";
pub const MORE_TO_SWEEP: &str = "idea.sweep-more";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MoreToSweepDTO {
    pub project: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum IdeaEventDTO {
    #[serde(rename = "CAPTURED")]
    Captured { project: String, title: String },
    #[serde(rename = "RETITLED")]
    Retitled { title: String },
    #[serde(rename = "DISCARDED")]
    Discarded,
    /// The idea went into the trash, with the title it had, until the time given in RFC 3339.
    #[serde(rename = "TRASHED")]
    Trashed { title: String, until: String },
    #[serde(rename = "RESTORED")]
    Restored,
}

pub mod refused {
    pub const ID_INVALID: &str = "idea-id-invalid";
    pub const TITLE_CONTROL_CHARACTER: &str = "idea-title-control-character";
    pub const TITLE_TOO_LONG: &str = "idea-title-too-long";
    pub const DISCARDED: &str = "idea-discarded";
    pub const IN_THE_TRASH: &str = "idea-in-the-trash";
    pub const NOT_IN_THE_TRASH: &str = "idea-not-in-the-trash";
    pub const NOT_AN_AUTHOR: &str = "not-an-author";

    pub const LIMIT_REACHED: &str = limits::LIMIT_REACHED;

    pub const EVERY: [&str; 8] = [
        ID_INVALID,
        TITLE_CONTROL_CHARACTER,
        TITLE_TOO_LONG,
        DISCARDED,
        IN_THE_TRASH,
        NOT_IN_THE_TRASH,
        NOT_AN_AUTHOR,
        LIMIT_REACHED,
    ];
}
