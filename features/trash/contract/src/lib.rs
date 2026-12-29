use serde::{Deserialize, Serialize};

/// A scene or an idea in a project's trash, as `GET /trash?project=` lists them, the newest first.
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

pub mod kind {
    pub const SCENE: &str = "scene";
    pub const IDEA: &str = "idea";

    pub const EVERY: [&str; 2] = [SCENE, IDEA];
}
