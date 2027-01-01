use serde::{Deserialize, Serialize};

/// A scene, an idea or a comment in a project's trash, as `GET /trash?project=` lists them, the newest first.
/// Only the project's owners and authors are told; a reader is refused as [`refused::NOT_AN_AUTHOR`].
/// `kind` is one of [`kind::EVERY`]. `deleted_by` is the account that deleted it, when an account did.
/// `until` is the time in RFC 3339 when it is deleted for good.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct TrashedDTO {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub deleted_by: Option<String>,
    pub until: String,
    /// What a comment in the trash was, where the thing is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<TrashedCommentDTO>,
}

/// A comment in a project's trash: the reading copy it was given on, if any, whether it is a reply,
/// how many replies it has, and whether it was seen by its writer alone, who is then the only one it is listed to.
/// Its title is the start of what it said.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct TrashedCommentDTO {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading_copy: Option<String>,
    #[serde(default)]
    pub reply: bool,
    #[serde(default)]
    pub replies: u32,
    #[serde(default)]
    pub private: bool,
}

/// How many things one page of a trash lists at most.
pub const PAGE: usize = 500;

/// A page of a project's trash, as many things as one page holds, and where the next page starts, if there is one.
/// The next page is asked for with `after=` and that start.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct TrashPageDTO {
    pub trashed: Vec<TrashedDTO>,
    pub next: Option<String>,
}

pub mod refused {
    pub const NOT_AN_AUTHOR: &str = "not-an-author";
    pub const AFTER_INVALID: &str = "trash-after-invalid";
}

pub mod kind {
    pub const SCENE: &str = "scene";
    pub const IDEA: &str = "idea";
    pub const COMMENT: &str = "comment";

    pub const EVERY: [&str; 3] = [SCENE, IDEA, COMMENT];
}
