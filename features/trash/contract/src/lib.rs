use serde::{Deserialize, Serialize};

/// A scene or an idea in a project's trash, as `GET /trash?project=` lists them, the newest first.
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

    pub const EVERY: [&str; 2] = [SCENE, IDEA];
}
