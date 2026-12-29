mod telling;
mod topic;
mod transformer;

use acting::Acting;
use admission::Caller::{Anyone, SignedIn};
use admission::{RouteOptions, Routes, TimeLimit};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::{Extension, Json, routing};
use email::{EmailAddress, InvalidEmailAddress};
use eventsourcing::{ServiceError, StoreError};
use invitations_contract::{
    DeclineInvitationRequest, InvitationPageDTO, InvitationSummaryDTO, InvitationToYouDTO,
    InviteRequest, ScopeDTO, WorkedWithDTO, refused,
};
use invitations_core::{
    InvitationError, InvitationId, InvitationsCore, InvitationsError, ProjectLink, Scope,
};
use serde::Deserialize;
use serving::Problem;

pub use telling::{TellingInvitations, TellingProjects};
pub use topic::InvitationsTopic;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InvitationChanges(#[serde(with = "live::as_text")] pub EmailAddress);

pub fn router(invitations: InvitationsCore) -> Routes {
    Routes::new()
        .route(
            "/invitations",
            routing::post(invite).get(list),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/invitations/mine",
            routing::get(mine),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/invitations/worked-with",
            routing::get(worked_with),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/invitations/{invitation}",
            routing::delete(withdraw),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/invitations/decline",
            routing::post(decline_by_token),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .with_state(invitations)
}

/// Invites several people at once, into the instance or into a project as one role:
/// addresses typed and, into a project, accounts picked.
async fn invite(
    State(invitations): State<InvitationsCore>,
    Extension(acting): Extension<Acting>,
    Json(request): Json<InviteRequest>,
) -> Result<(StatusCode, Json<Vec<InvitationSummaryDTO>>), Problem> {
    if invitations.links_to().is_none() {
        return Err(Problem::refused(
            refused::PUBLIC_URL_MISSING,
            "an invitation's link leads to where the instance is served, which it is not told",
        ));
    }
    let scope = match request.scope {
        ScopeDTO::Instance => Scope::Instance,
        ScopeDTO::Project { project, role } => Scope::Project {
            role: transformer::to_role(&role).ok_or_else(|| {
                Problem::unprocessable(
                    refused::ROLE_UNKNOWN,
                    "an invitation into a project invites as an owner, an author or a reader",
                )
            })?,
            project: ProjectLink::from(project.as_str()),
        },
    };
    let issued = invitations
        .invite_people(&acting, scope, &request.emails, &request.accounts)
        .await
        .map_err(problem_of)?;
    let listed = invitations
        .listed_as_issued(issued)
        .await
        .map_err(problem_of)?;

    Ok((
        StatusCode::CREATED,
        Json(listed.iter().map(transformer::to_summary_dto).collect()),
    ))
}

#[derive(Deserialize)]
struct AroundProject {
    project: String,
}

/// The people an owner of the project may pick to invite into it, among those they work with.
async fn worked_with(
    State(invitations): State<InvitationsCore>,
    Extension(acting): Extension<Acting>,
    Query(around): Query<AroundProject>,
) -> Result<Json<Vec<WorkedWithDTO>>, Problem> {
    let offered = invitations
        .people_to_pick(&acting, &around.project)
        .await
        .map_err(problem_of)?;

    Ok(Json(
        offered
            .iter()
            .map(transformer::to_worked_with_dto)
            .collect(),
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
    let after = paging.after.as_deref().map(to_invitation_id).transpose()?;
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

fn to_invitation_id(raw: &str) -> Result<InvitationId, Problem> {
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
    let invitation = to_invitation_id(&invitation)?;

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
        InvitationsError::NobodyInvited => Problem::rejected(refused::NOBODY_INVITED, refusal),
        InvitationsError::TooManyInvited { max, actual } => {
            Problem::rejected(refused::TOO_MANY_INVITED, refusal)
                .with("max", max)
                .with("actual", actual)
        }
        InvitationsError::NotWorkedWith => Problem::not_found(serving::NOT_FOUND, refusal),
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
        InvitationsError::LimitReached(reached) => {
            Problem::limit_reached(refused::LIMIT_REACHED, reached, reached.most)
        }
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
