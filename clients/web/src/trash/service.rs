use crate::projects::model::ProjectId;
use crate::shared::networking::http::ApiError;
use crate::trash::model::{Trashed, TrashedKind};

/// The scenes and ideas in a project's trash, the newest first.
pub async fn in_project(_project: &ProjectId) -> Result<Vec<Trashed>, ApiError> {
    // TODO T7
    Ok(Vec::new())
}

/// Takes a scene or an idea out of the trash, back where it was.
pub async fn restore(_kind: TrashedKind, _id: &str) -> Result<(), ApiError> {
    // TODO T5 T6
    Ok(())
}

/// Deletes a scene or an idea in the trash for good, before its time is over.
pub async fn delete_now(_trashed: &Trashed) -> Result<(), ApiError> {
    // TODO T5 T6
    Ok(())
}
