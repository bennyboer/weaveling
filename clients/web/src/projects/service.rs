use projects_contract::refused::TRASHED;
use projects_contract::{
    ChangeDetailsRequest, CreateProjectRequest, ProjectDTO, ProjectDetailsDTO,
    RenameProjectRequest, TrashedProjectDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::projects::model::{
    DescribedProject, Project, ProjectDetails, ProjectId, TrashedProject, Version,
};
use crate::shared::networking::http;
use crate::shared::networking::http::{ApiError, Refusal};
use crate::shared::networking::request::Request;
use quotation::QuotationMarks;

const PROJECTS: &str = "/api/projects";
const SUBJECT: &str = "project";

pub async fn list() -> Result<Vec<Project>, ApiError> {
    let listed: Vec<ProjectDTO> = http::got(PROJECTS, SUBJECT).await?;

    listed
        .into_iter()
        .map(crate::projects::service::to_project)
        .collect()
}

pub async fn create(name: &str, details: &ProjectDetails) -> Result<Project, ApiError> {
    let payload = CreateProjectRequest {
        name: name.to_owned(),
        language: details.language.clone(),
        quotation: details.quotation.map(|style| style.name().to_owned()),
        description: details.description.clone(),
    };
    let response = http::sent_with(Request::post(PROJECTS), &payload).await?;
    let made: ProjectDTO = http::parsed(response, SUBJECT).await?;

    crate::projects::service::to_project(made)
}

pub async fn one(id: &ProjectId) -> Result<Project, ApiError> {
    let found: ProjectDetailsDTO = http::got(&format!("{PROJECTS}/{id}"), SUBJECT).await?;

    crate::projects::service::to_listed_project(found)
}

/// Reads a listed project again.
/// If the project was moved to the trash, the error says so instead of saying it is unknown.
pub async fn still_listed(id: &ProjectId) -> Result<Project, ApiError> {
    match one(id).await {
        Err(ApiError::NotFound(subject)) => {
            let trashed = in_the_trash()
                .await
                .is_ok_and(|trashed| trashed.iter().any(|held| &held.id == id));
            if trashed {
                return Err(moved_to_the_trash());
            }

            Err(ApiError::NotFound(subject))
        }
        read => read,
    }
}

pub fn moved_to_the_trash() -> ApiError {
    ApiError::Rejected(Refusal {
        kind: Some(TRASHED.to_owned()),
        detail: String::new(),
        particulars: Vec::new(),
    })
}

pub async fn details(id: &ProjectId) -> Result<DescribedProject, ApiError> {
    let found: ProjectDetailsDTO = http::got(&format!("{PROJECTS}/{id}"), SUBJECT).await?;

    Ok(crate::projects::service::to_described_project(found))
}

pub async fn change_details(
    id: &ProjectId,
    details: &ProjectDetails,
    saved_against: Version,
) -> Result<DescribedProject, ApiError> {
    let payload = ChangeDetailsRequest {
        language: details.language.clone(),
        quotation: details.quotation.map(|style| style.name().to_owned()),
        description: details.description.clone(),
    };
    let response = http::sent_with(
        http::made_on(
            Request::put(&format!("{PROJECTS}/{id}/details")),
            saved_against.into(),
        ),
        &payload,
    )
    .await?;
    let changed: ProjectDetailsDTO = http::parsed(response, SUBJECT).await?;

    Ok(crate::projects::service::to_described_project(changed))
}

pub async fn rename(id: &ProjectId, name: &str, on: Version) -> Result<Project, ApiError> {
    let payload = RenameProjectRequest {
        name: name.to_owned(),
    };
    let response = http::sent_with(
        http::made_on(Request::patch(&format!("{PROJECTS}/{id}")), on.into()),
        &payload,
    )
    .await?;
    let renamed: ProjectDTO = http::parsed(response, SUBJECT).await?;

    crate::projects::service::to_project(renamed)
}

pub async fn trash(id: &ProjectId, on: Version) -> Result<(), ApiError> {
    let response = http::sent(http::made_on(
        Request::delete(&format!("{PROJECTS}/{id}")),
        on.into(),
    ))
    .await?;

    http::checked(response, SUBJECT).await.map(|_| ())
}

pub async fn in_the_trash() -> Result<Vec<TrashedProject>, ApiError> {
    let trashed: Vec<TrashedProjectDTO> = http::got(&format!("{PROJECTS}/trash"), SUBJECT).await?;

    trashed
        .into_iter()
        .map(crate::projects::service::to_trashed_project)
        .collect()
}

pub async fn restore(id: &ProjectId, on: Version) -> Result<(), ApiError> {
    let response = http::sent(http::made_on(
        Request::post(&format!("{PROJECTS}/{id}/restore")),
        on.into(),
    ))
    .await?;

    http::checked(response, SUBJECT).await.map(|_| ())
}

fn to_trashed_project(dto: TrashedProjectDTO) -> Result<TrashedProject, ApiError> {
    Ok(TrashedProject {
        id: ProjectId::from(dto.id),
        version: Version::from(dto.version),
        name: dto.name,
        until: OffsetDateTime::parse(&dto.until, &Rfc3339).map_err(|_| ApiError::Unexpected)?,
        restored: false,
    })
}

fn to_project(dto: ProjectDTO) -> Result<Project, ApiError> {
    let updated_at =
        OffsetDateTime::parse(&dto.updated_at, &Rfc3339).map_err(|_| ApiError::Unexpected)?;

    Ok(Project {
        id: ProjectId::from(dto.id),
        version: Version::from(dto.version),
        name: dto.name,
        updated_at,
        trashed: false,
    })
}

fn to_listed_project(dto: ProjectDetailsDTO) -> Result<Project, ApiError> {
    crate::projects::service::to_project(ProjectDTO {
        id: dto.id,
        version: dto.version,
        name: dto.name,
        created_at: dto.created_at,
        updated_at: dto.updated_at,
    })
}

fn to_described_project(dto: ProjectDetailsDTO) -> DescribedProject {
    DescribedProject {
        version: Version::from(dto.version),
        name: dto.name,
        details: ProjectDetails {
            language: dto.language,
            quotation: dto.quotation.as_deref().and_then(QuotationMarks::named),
            description: dto.description,
        },
    }
}
