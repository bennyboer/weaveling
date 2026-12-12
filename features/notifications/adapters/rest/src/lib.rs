mod telling;
mod topic;
mod transformer;

use admitting::Caller::{Anyone, SignedIn};
use admitting::Routes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::{AccountId, Agent, ServiceError, StoreError};
use notifications_contract::{
    ChooseChannelsRequest, NoticeDTO, NotificationSettingsDTO, OpenNoticesQuery,
    UnsubscribeLinkRequest, refused,
};
use notifications_core::{NotificationsCore, NotificationsError, SettingsError, UnsubscribeToken};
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
        .route(
            "/notifications/settings",
            routing::get(settings),
            &[SignedIn],
        )
        .route(
            "/notifications/settings/{kind}",
            routing::put(choose_channels),
            &[SignedIn],
        )
        .route(
            "/notifications/unsubscribe",
            routing::post(unsubscribe),
            &[Anyone],
        )
        .route(
            "/notifications/resubscribe",
            routing::post(resubscribe),
            &[Anyone],
        )
        .with_state(notifications)
}

async fn open(
    State(notifications): State<NotificationsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<OpenNoticesQuery>,
) -> Result<Json<Vec<NoticeDTO>>, Problem> {
    let open = notifications
        .open_for(&agent, transformer::channel_of(asked.channel))
        .await
        .map_err(problem_of)?;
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

/// Unsubscribes for the page the mail's link leads to, and for a mail program with one click.
/// The token comes in the address, as the mail's `List-Unsubscribe` header gives it (RFC 8058).
/// Any body, such as a mail program's `List-Unsubscribe=One-Click`, is ignored.
async fn unsubscribe(
    State(notifications): State<NotificationsCore>,
    Query(link): Query<UnsubscribeLinkRequest>,
) -> Result<StatusCode, Problem> {
    notifications
        .unsubscribe(&UnsubscribeToken::presented(&link.token))
        .await
        .map_err(unsubscribing_problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn resubscribe(
    State(notifications): State<NotificationsCore>,
    Query(link): Query<UnsubscribeLinkRequest>,
) -> Result<StatusCode, Problem> {
    notifications
        .resubscribe(&UnsubscribeToken::presented(&link.token))
        .await
        .map_err(unsubscribing_problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

fn unsubscribing_problem_of(failure: NotificationsError) -> Problem {
    match failure {
        NotificationsError::UnknownLink => {
            Problem::not_found(serving::NOT_FOUND, "there is no such unsubscribe link")
        }
        beyond_reach => Problem::unexpected(beyond_reach),
    }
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
