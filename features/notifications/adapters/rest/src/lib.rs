mod telling;
mod topic;
mod transformer;

use admitting::Caller::SignedIn;
use admitting::Routes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::{AccountId, Agent, ServiceError, StoreError};
use notifications_contract::{
    ChannelDTO, ChooseChannelsRequest, NoticeDTO, NotificationSettingDTO, NotificationSettingsDTO,
    kind,
};
use notifications_core::{NotificationsCore, NotificationsError};
use serving::Problem;

pub use telling::TellingNotices;
pub use topic::NotificationsTopic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeChanges(pub AccountId);

pub fn router(notifications: NotificationsCore) -> Routes {
    Routes::new()
        .route("/notifications", routing::get(open), &[SignedIn])
        .route(
            "/notifications/{notice}/dismissed",
            routing::post(dismiss),
            &[SignedIn],
        )
        .route("/notifications/settings", routing::get(settings), &[SignedIn])
        .route(
            "/notifications/settings/{kind}",
            routing::put(choose_channels),
            &[SignedIn],
        )
        .with_state(notifications)
}

async fn open(
    State(notifications): State<NotificationsCore>,
    Extension(agent): Extension<Agent>,
) -> Result<Json<Vec<NoticeDTO>>, Problem> {
    let open = notifications.open_for(&agent).await.map_err(problem_of)?;
    let names = notifications.names_in(&open).await.map_err(problem_of)?;

    Ok(Json(
        open.iter()
            .map(|notice| transformer::to_dto(notice, &names))
            .collect(),
    ))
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

// TODO 5b: each account's own choices, kept by the core, these the ones it starts with.
async fn settings() -> Json<NotificationSettingsDTO> {
    let setting = |kind: &str, channels: Vec<ChannelDTO>| NotificationSettingDTO {
        kind: kind.to_owned(),
        channels,
    };

    Json(NotificationSettingsDTO {
        settings: vec![
            setting(kind::MENTIONED, vec![ChannelDTO::Bell, ChannelDTO::Mail]),
            setting(kind::SHARED_WITH_YOU, vec![ChannelDTO::Bell, ChannelDTO::Mail]),
            setting(kind::ROLE_CHANGED, vec![ChannelDTO::Bell]),
        ],
    })
}

// TODO 5b: the channels chosen kept for the account.
async fn choose_channels(
    Path(chosen_for): Path<String>,
    Json(_chosen): Json<ChooseChannelsRequest>,
) -> Result<StatusCode, Problem> {
    if !kind::EVERY.contains(&chosen_for.as_str()) {
        return Err(Problem::not_found(
            serving::NOT_FOUND,
            "there is no such kind of notice",
        ));
    }

    Ok(StatusCode::NO_CONTENT)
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
