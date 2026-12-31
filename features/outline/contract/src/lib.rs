use serde::{Deserialize, Serialize};

pub const STARTED: &str = "outline.started";
pub const SECTION_ADDED: &str = "outline.section-added";
pub const SECTION_RETITLED: &str = "outline.section-retitled";
pub const SECTION_MOVED: &str = "outline.section-moved";
pub const SECTION_PROMOTED: &str = "outline.section-promoted";
pub const SECTION_DEMOTED: &str = "outline.section-demoted";
pub const SECTION_REMOVED: &str = "outline.section-removed";
pub const ATTACHED: &str = "outline.attached";
pub const DETACHED: &str = "outline.detached";
pub const DISCARDED: &str = "outline.discarded";
pub const EVERY_OUTLINE: &str = "outline.#";
pub const STATE_CHANGED: &str = "state.outline.changed";

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AttachmentDTO {
    Scene { id: String },
    Idea { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PlacedSectionDTO {
    pub section: String,
    pub parent: Option<String>,
    pub title: String,
    pub attachments: Vec<AttachmentDTO>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct OutlineDTO {
    pub id: String,
    pub version: u64,
    pub project: String,
    pub sections: Vec<PlacedSectionDTO>,
}

/// An outline's whole state after a change, told to other features.
/// Only the newest version counts, so a listener can keep just the latest and ignore late ones.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct OutlineStateDTO {
    pub outline: String,
    pub project: String,
    pub version: u64,
    pub discarded: bool,
    /// The sections in reading order, each after its parent.
    pub sections: Vec<SectionStateDTO>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SectionStateDTO {
    pub section: String,
    pub parent: Option<String>,
    pub title: String,
    pub attachments: Vec<AttachmentDTO>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ChangedSectionDTO {
    pub section: String,
    pub parent: Option<String>,
    pub title: String,
    pub attachments: Option<Vec<AttachmentDTO>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct OutlineChangeDTO {
    pub id: String,
    /// The version the change was decided from.
    /// A reply that leaves the attachments out is only valid for a client that has exactly this version.
    pub since: u64,
    pub version: u64,
    pub project: String,
    pub sections: Vec<ChangedSectionDTO>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AddedSectionResponse {
    pub section: String,
    pub outline: OutlineChangeDTO,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct OpenOutlineRequest {
    pub project: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AddSectionRequest {
    pub under: Option<String>,
    pub after: Option<String>,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RetitleSectionRequest {
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MoveSectionRequest {
    pub under: Option<String>,
    pub after: Option<String>,
}

/// A removed section to put back with its id: where it sat, its title, the sections that were inside it
/// and what was attached to it, in their order.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RestoreSectionRequest {
    pub under: Option<String>,
    pub after: Option<String>,
    pub title: String,
    pub children: Vec<String>,
    pub attachments: Vec<AttachmentDTO>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AttachRequest {
    pub attachment: AttachmentDTO,
    pub section: String,
    pub after: Option<AttachmentDTO>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum OutlineEventDTO {
    #[serde(rename = "STARTED")]
    Started { project: String },
    #[serde(rename = "SECTION_ADDED")]
    SectionAdded {
        section: String,
        under: Option<String>,
        after: Option<String>,
        title: String,
    },
    #[serde(rename = "SECTION_RETITLED")]
    SectionRetitled { section: String, title: String },
    #[serde(rename = "SECTION_MOVED")]
    SectionMoved {
        section: String,
        under: Option<String>,
        after: Option<String>,
    },
    #[serde(rename = "SECTION_PROMOTED")]
    SectionPromoted { section: String },
    #[serde(rename = "SECTION_DEMOTED")]
    SectionDemoted { section: String },
    #[serde(rename = "SECTION_REMOVED")]
    SectionRemoved { section: String },
    #[serde(rename = "ATTACHED")]
    Attached {
        attachment: AttachmentDTO,
        to: String,
        after: Option<AttachmentDTO>,
    },
    #[serde(rename = "DETACHED")]
    Detached {
        attachment: AttachmentDTO,
        from: String,
    },
    #[serde(rename = "DISCARDED")]
    Discarded,
}

pub mod refused {
    pub const ID_INVALID: &str = "outline-id-invalid";
    pub const TITLE_CONTROL_CHARACTER: &str = "section-title-control-character";
    pub const TITLE_TOO_LONG: &str = "section-title-too-long";
    pub const NO_SUCH_KIND: &str = "outline-holds-no-such-kind";
    pub const NO_SUCH_SECTION: &str = "section-not-found";
    pub const WOULD_CONTAIN_ITSELF: &str = "section-would-contain-itself";
    pub const NO_SUCH_NEIGHBOUR: &str = "section-neighbour-not-found";
    pub const ALREADY_THERE: &str = "section-already-there";
    pub const NOT_ATTACHED: &str = "not-in-the-outline";
    pub const DISCARDED: &str = "outline-discarded";
    pub const NOT_AN_AUTHOR: &str = "not-an-author";

    pub const LIMIT_REACHED: &str = limits::LIMIT_REACHED;

    pub const EVERY: [&str; 11] = [
        ID_INVALID,
        TITLE_CONTROL_CHARACTER,
        TITLE_TOO_LONG,
        NO_SUCH_KIND,
        NO_SUCH_SECTION,
        WOULD_CONTAIN_ITSELF,
        NO_SUCH_NEIGHBOUR,
        NOT_ATTACHED,
        DISCARDED,
        NOT_AN_AUTHOR,
        LIMIT_REACHED,
    ];
}
