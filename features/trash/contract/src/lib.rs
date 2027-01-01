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
    /// Whether it is private, listed only to whoever deleted it.
    #[serde(default)]
    pub private: bool,
    /// How many things went into the trash with it, such as a comment's replies.
    #[serde(default)]
    pub taken_along: u32,
    /// Where it lay, if that is worth telling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<WithinDTO>,
}

/// Where a thing in the trash lay: another thing by its kind and id, as the feature it belongs to names them,
/// such as `reading_copy` for the copy a comment was given on, or `comment` for the one a reply answers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct WithinDTO {
    pub kind: String,
    pub id: String,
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
