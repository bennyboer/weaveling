mod telling;
mod topic;
mod transformer;

use acting::Acting;
use admitting::Caller::{Anyone, SignedIn};
use admitting::Routes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::{Extension, Json, routing};
use email::{EmailAddress, InvalidEmailAddress};
use eventsourcing::{ServiceError, StoreError};
use invitations_contract::{
    DeclineInvitationRequest, InvitationPageDTO, InvitationSummaryDTO, InvitationToYouDTO,
    InviteRequest, ScopeDTO, refused,
};
use invitations_core::{
    InvitationError, InvitationId, InvitationsCore, InvitationsError, ListedInvitation, Status,
};
use serde::Deserialize;
use serving::Problem;

pub use telling::TellingInvitations;
pub use topic::InvitationsTopic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationChanges(pub EmailAddress);

pub fn router(invitations: InvitationsCore) -> Routes {
    Routes::new()
        .route("/invitations", routing::post(invite).get(list), &[SignedIn])
        .route("/invitations/mine", routing::get(mine), &[SignedIn])
        .route(
            "/invitations/{invitation}",
            routing::delete(withdraw),
            &[SignedIn],
        )
        .route(
            "/invitations/decline",
            routing::post(decline_by_token),
            &[Anyone],
        )
        .with_state(invitations)
}

async fn invite(
    State(invitations): State<InvitationsCore>,
    Extension(acting): Extension<Acting>,
    Json(request): Json<InviteRequest>,
) -> Result<(StatusCode, Json<InvitationSummaryDTO>), Problem> {
    let origin = invitations.links_to().map(str::to_owned).ok_or_else(|| {
        Problem::refused(
            refused::PUBLIC_URL_MISSING,
            "an invitation's link leads to where the instance is served, which it is not told",
        )
    })?;
    let origin = origin.as_str();

    let summary = match &request.scope {
        ScopeDTO::Instance => {
            invitations
                .invite_to_instance(&acting, &request.email, origin)
                .await
        }
        ScopeDTO::Project { project, role } => {
            let as_whom = transformer::to_role(role).ok_or_else(|| {
                Problem::unprocessable(
                    refused::ROLE_UNKNOWN,
                    "an invitation into a project invites as an owner, an author or a reader",
                )
            })?;

            invitations
                .invite_to_project(&acting, project, as_whom, &request.email, origin)
                .await
        }
    }
    .map_err(problem_of)?;

    Ok((
        StatusCode::CREATED,
        Json(transformer::to_summary_dto(&ListedInvitation {
            summary,
            status: Status::Open,
        })),
    ))
}

async fn mine(
    State(invitations): State<InvitationsCore>,
    Extension(acting): Extension<Acting>,
) -> Result<Json<Vec<InvitationToYouDTO>>, Problem> {
    let yours = invitations
        .invitations_to(&acting)
        .await
        .map_err(problem_of)?;

    Ok(Json(yours.iter().map(transformer::to_you_dto).collect()))
}

pub const PAGE: usize = 100;

#[derive(Deserialize)]
struct Paging {
    project: Option<String>,
    after: Option<String>,
}

async fn list(
    State(invitations): State<InvitationsCore>,
    Extension(acting): Extension<Acting>,
    Query(paging): Query<Paging>,
) -> Result<Json<InvitationPageDTO>, Problem> {
    let after = paging.after.as_deref().map(invitation_named).transpose()?;
    let mut found = match paging.project.as_deref() {
        None => {
            invitations
                .instance_invitations(&acting, after.as_ref(), PAGE + 1)
                .await
        }
        Some(project) => {
            invitations
                .project_invitations(&acting, project, after.as_ref(), PAGE + 1)
                .await
        }
    }
    .map_err(problem_of)?;
    let more = found.len() > PAGE;
    found.truncate(PAGE);

    Ok(Json(InvitationPageDTO {
        next: more
            .then(|| found.last().map(|last| last.summary.id.to_string()))
            .flatten(),
        invitations: found.iter().map(transformer::to_summary_dto).collect(),
    }))
}

fn invitation_named(raw: &str) -> Result<InvitationId, Problem> {
    raw.parse().map_err(|_| {
        Problem::rejected(refused::INVITATION_ID_INVALID, "this is no invitation's id")
    })
}

async fn decline_by_token(
    State(invitations): State<InvitationsCore>,
    Json(request): Json<DeclineInvitationRequest>,
) -> Result<StatusCode, Problem> {
    invitations
        .decline_by_token(&request.token)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn withdraw(
    State(invitations): State<InvitationsCore>,
    Extension(acting): Extension<Acting>,
    Path(invitation): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, Problem> {
    let invitation = invitation_named(&invitation)?;

    invitations
        .withdraw(&acting, &invitation, serving::demanded(&headers)?)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

fn problem_of(refusal: InvitationsError) -> Problem {
    match refusal {
        InvitationsError::NotAnOperator => Problem::forbidden(refused::NOT_AN_OPERATOR, refusal),
        InvitationsError::NotAnOwner => Problem::forbidden(refused::NOT_AN_OWNER, refusal),
        InvitationsError::ProjectNotThere => Problem::not_found(serving::NOT_FOUND, refusal),
        InvitationsError::InvitationInvalid => {
            Problem::unprocessable(refused::INVITATION_INVALID, refusal)
        }
        InvitationsError::InvitationExpired => {
            Problem::unprocessable(refused::INVITATION_EXPIRED, refusal)
        }
        InvitationsError::InvalidEmail(reason) => match reason {
            InvalidEmailAddress::Malformed => {
                Problem::unprocessable(refused::EMAIL_MALFORMED, reason)
            }
            InvalidEmailAddress::TooLong { max, actual } => {
                Problem::unprocessable(refused::EMAIL_TOO_LONG, reason)
                    .with("max", max)
                    .with("actual", actual)
            }
        },
        InvitationsError::Throttled { wait } => Problem::waiting(refused::THROTTLED, refusal, wait),
        InvitationsError::Events(ServiceError::NotFound { .. }) => {
            Problem::not_found(refused::INVITATION_NOT_FOUND, "there is no such invitation")
        }
        InvitationsError::Events(ServiceError::Refused(InvitationError::AlreadyAccepted)) => {
            Problem::refused(refused::INVITATION_ALREADY_ACCEPTED, refusal)
        }
        InvitationsError::Events(ServiceError::Store(StoreError::Outdated {
            ref kind, ..
        })) => Problem::outdated(kind),
        unserveable => Problem::unexpected(unserveable),
    }
}
