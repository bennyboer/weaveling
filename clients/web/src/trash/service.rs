use trash_contract::TrashPageDTO;

use crate::projects::model::ProjectId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::trash::model::{Trashed, TrashedKind};

const TRASH: &str = "/api/trash";
const SUBJECT: &str = "trash";

/// The scenes, ideas and comments in a project's trash, the newest first.
/// It asks page by page until the last.
pub async fn in_project(project: &ProjectId) -> Result<Vec<Trashed>, ApiError> {
    let mut listed = Vec::new();
    let mut after: Option<String> = None;

    loop {
        let asked = match &after {
            Some(last) => format!("{TRASH}?project={project}&after={last}"),
            None => format!("{TRASH}?project={project}"),
        };
        let page: TrashPageDTO = http::got(&asked, SUBJECT).await?;
        for told in page.trashed {
            listed.push(crate::trash::model::to_trashed(told)?);
        }

        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(listed),
        }
    }
}

/// Takes a scene, an idea or a comment out of the trash, back where it was.
pub async fn restore(kind: TrashedKind, id: &str) -> Result<(), ApiError> {
    match kind {
        TrashedKind::Idea => crate::ideas::service::restore(id).await,
        TrashedKind::Scene => crate::scenes::service::restore(id).await,
        TrashedKind::Comment => crate::comments::service::restore(id).await,
    }
}

/// Deletes a scene, an idea or a comment in the trash for good, before its time is over.
pub async fn delete_now(trashed: &Trashed) -> Result<(), ApiError> {
    match trashed.kind {
        TrashedKind::Idea => crate::ideas::service::purge(&trashed.id).await,
        TrashedKind::Scene => crate::scenes::service::purge(&trashed.id).await,
        TrashedKind::Comment => crate::comments::service::purge(&trashed.id).await,
    }
}
