use ideas_contract::{CaptureIdeaRequest, IdeaDTO, IdeaPageDTO, RetitleIdeaRequest};

use crate::ideas::model::{Idea, IdeaId};
use crate::ideas::written;
use crate::projects::model::ProjectId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const IDEAS: &str = "/api/ideas";
const SUBJECT: &str = "idea";

pub async fn list(project: &ProjectId) -> Result<Vec<Idea>, ApiError> {
    let mut listed = Vec::new();
    let mut after: Option<String> = None;

    loop {
        let asked = match &after {
            Some(last) => format!("{IDEAS}?project={project}&after={last}"),
            None => format!("{IDEAS}?project={project}"),
        };
        let page: IdeaPageDTO = http::got(&asked, SUBJECT).await?;
        listed.extend(page.ideas.into_iter().map(crate::ideas::service::to_idea));

        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(written::caught_up(project, listed)),
        }
    }
}

pub async fn capture(project: &ProjectId, title: &str) -> Result<Idea, ApiError> {
    let payload = CaptureIdeaRequest {
        project: project.to_string(),
        title: title.to_owned(),
    };
    let response = http::sent_with(Request::post(IDEAS), &payload).await?;

    let found: IdeaDTO = http::parsed(response, SUBJECT).await?;

    Ok(kept(crate::ideas::service::to_idea(found)))
}

pub async fn retitle(id: &IdeaId, title: &str, on: u64) -> Result<Idea, ApiError> {
    let payload = RetitleIdeaRequest {
        title: title.to_owned(),
    };
    let response = http::sent_with(
        http::made_on(Request::patch(&format!("{IDEAS}/{id}")), on),
        &payload,
    )
    .await?;

    let found: IdeaDTO = http::parsed(response, SUBJECT).await?;

    Ok(kept(crate::ideas::service::to_idea(found)))
}

fn kept(idea: Idea) -> Idea {
    written::remember(&idea);

    idea
}

fn to_idea(dto: IdeaDTO) -> Idea {
    Idea {
        id: IdeaId::from(dto.id),
        version: dto.version,
        project: ProjectId::from(dto.project),
        title: dto.title,
    }
}

pub async fn get(id: &IdeaId) -> Result<Idea, ApiError> {
    let found: IdeaDTO = http::got(&format!("{IDEAS}/{id}"), SUBJECT).await?;

    Ok(crate::ideas::service::to_idea(found))
}

/// Deletes an idea, which puts it into the project's trash.
pub async fn delete(id: &IdeaId, on: u64) -> Result<(), ApiError> {
    let response = http::sent(http::made_on(Request::delete(&format!("{IDEAS}/{id}")), on)).await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}

/// Takes an idea out of the trash, back into its project.
pub async fn restore(id: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{IDEAS}/{id}/restore"))).await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}

/// Deletes an idea in the trash for good.
pub async fn purge(id: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{IDEAS}/{id}/purge"))).await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}
