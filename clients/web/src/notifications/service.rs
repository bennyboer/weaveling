use gloo_net::http::Request;
use notifications_contract::{AboutDTO, NoticeDTO};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::feedback::model::FeedbackId;
use crate::http;
use crate::http::ApiError;
use crate::members::listed::Role;
use crate::notifications::notice::{News, Told};

const NOTIFICATIONS: &str = "/api/notifications";
const NOTICE: &str = "notice";

fn read(told: NoticeDTO) -> Result<News, ApiError> {
    let name_of = |id: &str| told.names.get(id).cloned();
    let (project, by, what) = match told.about {
        AboutDTO::RoleChanged { project, role, by } => (
            project,
            by,
            Told::RoleChanged {
                role: Role::of(&role).ok_or(ApiError::Unexpected)?,
            },
        ),
        AboutDTO::Mentioned {
            project,
            feedback,
            by,
        } => (
            project.clone(),
            Some(by),
            Told::Mentioned {
                project,
                feedback: FeedbackId::from(feedback),
            },
        ),
        AboutDTO::SharedWithYou {
            project, token, by, ..
        } => (project, by, Told::SharedWithYou { token }),
    };

    Ok(News {
        noted_at: OffsetDateTime::parse(&told.noted_at, &Rfc3339)
            .map_err(|_| ApiError::Unexpected)?,
        project_name: name_of(&project),
        by_name: by.as_deref().and_then(name_of),
        told: what,
        id: told.id,
        version: told.version,
    })
}

pub async fn open() -> Result<Vec<News>, ApiError> {
    let told: Vec<NoticeDTO> =
        http::parsed(http::sent(Request::get(NOTIFICATIONS)).await?, NOTICE).await?;

    told.into_iter().map(read).collect()
}

pub async fn dismiss(notice: &str, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(
            Request::post(&format!("{NOTIFICATIONS}/{notice}/dismissed")),
            on,
        ))
        .await?,
        NOTICE,
    )
    .await
    .map(|_| ())
}
