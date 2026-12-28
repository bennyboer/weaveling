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
}

pub mod refused {
    pub const ID_INVALID: &str = "idea-id-invalid";
    pub const TITLE_CONTROL_CHARACTER: &str = "idea-title-control-character";
    pub const TITLE_TOO_LONG: &str = "idea-title-too-long";
    pub const DISCARDED: &str = "idea-discarded";
    pub const NOT_AN_AUTHOR: &str = "not-an-author";

    pub const LIMIT_REACHED: &str = limits::LIMIT_REACHED;

    pub const EVERY: [&str; 6] = [
        ID_INVALID,
        TITLE_CONTROL_CHARACTER,
        TITLE_TOO_LONG,
        DISCARDED,
        NOT_AN_AUTHOR,
        LIMIT_REACHED,
    ];
}
