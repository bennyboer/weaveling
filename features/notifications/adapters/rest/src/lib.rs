mod telling;
mod topic;
mod transformer;

use admission::Caller::SignedIn;
use admission::{RouteOptions, Routes, TimeLimit};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing;
use axum::{Extension, Json};
use std::slice;

use eventsourcing::{AccountId, Agent, ServiceError, StoreError};
use notifications_contract::{
    ChooseChannelsRequest, NoticeDTO, NotificationSettingsDTO, OpenNoticesQuery,
    OpenNoticesResponse, refused,
};
use notifications_core::{NotificationsCore, NotificationsError, SettingsError};
use serving::Problem;

pub use telling::{TellingNotices, TellingProjects};
pub use topic::NotificationsTopic;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NoticeChanges(#[serde(with = "live::as_text")] pub AccountId);

pub fn router(notifications: NotificationsCore) -> Routes {
    Routes::new()
        .route(
            "/notifications",
            routing::get(open),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/notifications/{notice}",
            routing::get(open_one),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/notifications/{notice}/dismissed",
            routing::post(dismiss),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/notifications/settings",
            routing::get(settings),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/notifications/settings/{kind}",
            routing::put(choose_channels),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .with_state(notifications)
}

async fn open(
    State(notifications): State<NotificationsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<OpenNoticesQuery>,
) -> Result<Json<OpenNoticesResponse>, Problem> {
    let channel = transformer::channel_of(asked.channel);
    let open = notifications
        .open_for(&agent, channel)
        .await
        .map_err(problem_of)?;
    let count = notifications
        .count_open_for(&agent, channel)
        .await
        .map_err(problem_of)?;
    let names = notifications.names_in(&open).await.map_err(problem_of)?;

    Ok(Json(OpenNoticesResponse {
        notices: open
            .iter()
            .map(|notice| transformer::to_dto(notice, &names))
            .collect(),
        count,
    }))
}

async fn open_one(
    State(notifications): State<NotificationsCore>,
    Extension(agent): Extension<Agent>,
    Path(notice): Path<String>,
    Query(asked): Query<OpenNoticesQuery>,
) -> Result<Json<NoticeDTO>, Problem> {
    let open = notifications
        .open_one(&notice, &agent, transformer::channel_of(asked.channel))
        .await
        .map_err(problem_of)?;
    let names = notifications
        .names_in(slice::from_ref(&open))
        .await
        .map_err(problem_of)?;

    Ok(Json(transformer::to_dto(&open, &names)))
}

async fn dismiss(
    State(notifications): State<NotificationsCore>,
    Extension(agent): Extension<Agent>,
    Path(notice): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, Problem> {
    notifications
        .dismiss(&notice, serving::demanded(&headers)?, &agent)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn settings(
    State(notifications): State<NotificationsCore>,
    Extension(agent): Extension<Agent>,
) -> Result<Json<NotificationSettingsDTO>, Problem> {
    let settings = notifications
        .settings_of(&agent)
        .await
        .map_err(settings_problem_of)?;

    Ok(Json(transformer::settings_dto(&settings)))
}

async fn choose_channels(
    State(notifications): State<NotificationsCore>,
    Extension(agent): Extension<Agent>,
    Path(chosen_for): Path<String>,
    Json(chosen): Json<ChooseChannelsRequest>,
) -> Result<StatusCode, Problem> {
    let kind = transformer::kind_named(&chosen_for)
        .ok_or_else(|| Problem::not_found(serving::NOT_FOUND, "there is no such kind of notice"))?;
    notifications
        .choose_channels(kind, transformer::channels_of(&chosen.channels), &agent)
        .await
        .map_err(settings_problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

fn settings_problem_of(failure: NotificationsError) -> Problem {
    match failure {
        NotificationsError::Settings(ServiceError::NotFound { .. }) => Problem::not_found(
            serving::NOT_FOUND,
            "only an account has notification settings",
        ),
        NotificationsError::Settings(ServiceError::Refused(SettingsError::ChannelNotOffered)) => {
            Problem::unprocessable(
                refused::CHANNEL_NOT_OFFERED,
                "this kind of notice does not come by that channel",
            )
        }
        beyond_reach => Problem::unexpected(beyond_reach),
    }
}

fn problem_of(failure: NotificationsError) -> Problem {
    match failure {
        NotificationsError::InvalidId(_)
        | NotificationsError::Events(ServiceError::NotFound { .. }) => {
            Problem::not_found(serving::NOT_FOUND, "there is no such notice")
        }
        NotificationsError::Events(ServiceError::Store(StoreError::Outdated {
            ref kind, ..
        })) => Problem::outdated(kind),
        beyond_reach => Problem::unexpected(beyond_reach),
    }
}
