use time::OffsetDateTime;

use crate::assets::model::{AssetId, Use};
use crate::projects::model::ProjectId;

/// Whose assets the dialog offers: the project's, or everything the signed-in account uploaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Whose {
    Project,
    Mine,
}

/// Where an offered asset is kept, as far as this project is concerned.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Kept {
    Here,
    Own,
    Elsewhere(Option<String>),
}

/// An asset offered in the grid: its id, when it was uploaded, where it is kept,
/// and the project that holds it, if one does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Offered {
    pub(super) id: AssetId,
    pub(super) uploaded_at: OffsetDateTime,
    pub(super) kept: Kept,
    pub(super) project: Option<ProjectId>,
}

/// An asset that could not be deleted because it is in use, and what uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct InUse {
    pub(super) id: AssetId,
    pub(super) project: Option<ProjectId>,
    pub(super) uses: Vec<Use>,
}
