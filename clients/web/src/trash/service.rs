use trash_contract::TrashedDTO;

use crate::projects::model::ProjectId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::trash::model::{Trashed, TrashedKind};

const TRASH: &str = "/api/trash";
const SUBJECT: &str = "trash";

/// The scenes and ideas in a project's trash, the newest first.
pub async fn in_project(project: &ProjectId) -> Result<Vec<Trashed>, ApiError> {
    let told: Vec<TrashedDTO> = http::got(&format!("{TRASH}?project={project}"), SUBJECT).await?;

    told.into_iter()
        .map(crate::trash::model::to_trashed)
        .collect()
}

/// Takes a scene or an idea out of the trash, back where it was.
pub async fn restore(kind: TrashedKind, id: &str) -> Result<(), ApiError> {
    match kind {
        TrashedKind::Idea => crate::ideas::service::restore(id).await,
        TrashedKind::Scene => crate::scenes::service::restore(id).await,
    }
}

/// Deletes a scene or an idea in the trash for good, before its time is over.
pub async fn delete_now(trashed: &Trashed) -> Result<(), ApiError> {
    match trashed.kind {
        TrashedKind::Idea => crate::ideas::service::purge(&trashed.id).await,
        TrashedKind::Scene => crate::scenes::service::purge(&trashed.id).await,
    }
}
