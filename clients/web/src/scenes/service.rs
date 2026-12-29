use scenes_contract::{
    CreateSceneRequest, LinkIdeaRequest, QuotationRestylingDTO, RetitleSceneRequest, SceneDTO,
    ScenePageDTO,
};

use crate::ideas::model::IdeaId;
use crate::projects::model::ProjectId;
use crate::scenes::model::{Scene, SceneId, SceneSummary};
use crate::scenes::restyling::QuotationRestyling;
use crate::scenes::written;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const SCENES: &str = "/api/scenes";
const SUBJECT: &str = "scene";
const RESTYLING: &str = "rewriting of the quotation marks";

pub async fn open(id: &SceneId) -> Result<Scene, ApiError> {
    let found: SceneDTO = http::got(&format!("{SCENES}/{id}"), SUBJECT).await?;

    Ok(crate::scenes::service::to_scene(found))
}

pub async fn retitle(id: &SceneId, title: &str, on: u64) -> Result<Scene, ApiError> {
    let payload = RetitleSceneRequest {
        title: title.to_owned(),
    };
    let response = http::sent_with(
        http::made_on(Request::patch(&format!("{SCENES}/{id}")), on),
        &payload,
    )
    .await?;

    let found: SceneDTO = http::parsed(response, SUBJECT).await?;

    Ok(crate::scenes::service::to_scene(found))
}

pub async fn link(id: &SceneId, idea: &IdeaId, on: u64) -> Result<Scene, ApiError> {
    let payload = LinkIdeaRequest {
        idea: idea.to_string(),
    };
    let response = http::sent_with(
        http::made_on(Request::post(&format!("{SCENES}/{id}/ideas")), on),
        &payload,
    )
    .await?;

    let found: SceneDTO = http::parsed(response, SUBJECT).await?;

    Ok(crate::scenes::service::to_scene(found))
}

pub async fn unlink(id: &SceneId, idea: &IdeaId, on: u64) -> Result<Scene, ApiError> {
    let response = http::sent(http::made_on(
        Request::delete(&format!("{SCENES}/{id}/ideas/{idea}")),
        on,
    ))
    .await?;

    let found: SceneDTO = http::parsed(response, SUBJECT).await?;

    Ok(crate::scenes::service::to_scene(found))
}

pub async fn delete(id: &SceneId, on: u64) -> Result<(), ApiError> {
    let response = http::sent(http::made_on(
        Request::delete(&format!("{SCENES}/{id}")),
        on,
    ))
    .await?;
    http::checked(response, SUBJECT).await?;
    written::forget(id);

    Ok(())
}

/// Takes a scene out of the trash, back to its place in the outline.
pub async fn restore(id: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{SCENES}/{id}/restore"))).await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}

/// Deletes a scene in the trash for good.
pub async fn purge(id: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{SCENES}/{id}/purge"))).await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}

pub async fn in_project(project: &ProjectId) -> Result<Vec<SceneSummary>, ApiError> {
    let mut listed = Vec::new();
    let mut after: Option<String> = None;

    loop {
        let asked = match &after {
            Some(last) => format!("{SCENES}?project={project}&after={last}"),
            None => format!("{SCENES}?project={project}"),
        };
        let page: ScenePageDTO = http::got(&asked, SUBJECT).await?;
        listed.extend(
            page.scenes
                .into_iter()
                .map(crate::scenes::model::to_scene_summary),
        );

        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(written::caught_up(project, listed)),
        }
    }
}

pub async fn quotation_restyling(
    project: &ProjectId,
) -> Result<Option<QuotationRestyling>, ApiError> {
    let response = http::sent(Request::get(&format!(
        "{SCENES}/quotation-restylings/{project}"
    )))
    .await?;
    if response.status() == 404 {
        return Ok(None);
    }
    let found: QuotationRestylingDTO = http::parsed(response, RESTYLING).await?;

    Ok(Some(crate::scenes::restyling::to_quotation_restyling(
        found,
    )))
}

pub async fn create(project: &ProjectId) -> Result<Scene, ApiError> {
    let payload = CreateSceneRequest {
        project: project.to_string(),
    };
    let response = http::sent_with(Request::post(SCENES), &payload).await?;
    let found: SceneDTO = http::parsed(response, SUBJECT).await?;
    let made = crate::scenes::service::to_scene(found);
    written::remember(project, made.summarized());

    Ok(made)
}

fn to_scene(dto: SceneDTO) -> Scene {
    Scene {
        id: SceneId::from(dto.id),
        title: dto.title,
        ideas: dto.ideas.into_iter().map(IdeaId::from).collect(),
        text: dto.text,
        version: dto.version,
    }
}
