mod joining;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing;
use axum::{Extension, Json, Router};
use eventsourcing::Agent;
use guests_contract::{
    GuestInvitationDTO, InvitationsOnQuery, MakeGuestInvitationRequest, SubjectDTO, refused,
};
use guests_core::{
    GuestInvitationSummary, GuestsCore, GuestsError, InvalidGuestName, InvalidPassword,
    InvalidPurpose, InvitationAsked, ReadingCopyLink, Subject,
};
use serving::Problem;

pub use joining::router_for_anyone;

pub fn router(guests: GuestsCore) -> Router {
    Router::new()
        .route(
            "/guests/invitations",
            routing::get(invitations_on).post(issue),
        )
        .route(
            "/guests/invitations/{invitation}/withdrawn",
            routing::post(withdraw),
        )
        .with_state(guests)
        .merge(joining::router_for_accounts())
}

async fn invitations_on(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<InvitationsOnQuery>,
) -> Result<Json<Vec<GuestInvitationDTO>>, Problem> {
    let listed = guests
        .invitations_on(&subject_of(asked.subject), &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(listed.iter().map(to_dto).collect()))
}

async fn issue(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Json(asked): Json<MakeGuestInvitationRequest>,
) -> Result<(StatusCode, Json<GuestInvitationDTO>), Problem> {
    let issued = guests
        .issue(
            &subject_of(asked.subject),
            InvitationAsked {
                purpose: asked.purpose,
                at_most: asked.at_most,
                password: asked.password,
            },
            &agent,
        )
        .await
        .map_err(problem_of)?;

    Ok((StatusCode::CREATED, Json(to_dto(&issued))))
}

async fn withdraw(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Path(invitation): Path<String>,
) -> Result<StatusCode, Problem> {
    guests
        .withdraw(&invitation, &agent)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

fn subject_of(subject: SubjectDTO) -> Subject {
    match subject {
        SubjectDTO::ReadingCopy(copy) => Subject::ReadingCopy(ReadingCopyLink::from(copy.as_str())),
    }
}

fn subject_dto(subject: &Subject) -> SubjectDTO {
    match subject {
        Subject::ReadingCopy(copy) => SubjectDTO::ReadingCopy(copy.to_string()),
    }
}

fn to_dto(invitation: &GuestInvitationSummary) -> GuestInvitationDTO {
    GuestInvitationDTO {
        id: invitation.id.to_string(),
        purpose: invitation.purpose.as_str().to_owned(),
        token: invitation
            .stands()
            .then(|| invitation.token.as_str().to_owned()),
        joined: invitation.joined,
        at_most: invitation.at_most,
        asks_password: invitation.asks_password,
        issued_at: clock::text::serialize(invitation.issued_at),
        withdrawn_at: invitation.withdrawn_at.map(clock::text::serialize),
    }
}

fn problem_of(refusal: GuestsError) -> Problem {
    match refusal {
        GuestsError::InvalidPurpose(reason) => match reason {
            InvalidPurpose::Blank => Problem::rejected(refused::PURPOSE_BLANK, reason),
            InvalidPurpose::ControlCharacter => {
                Problem::rejected(refused::PURPOSE_CONTROL_CHARACTER, reason)
            }
            InvalidPurpose::TooLong { max, actual } => {
                Problem::rejected(refused::PURPOSE_TOO_LONG, reason)
                    .with("max", max)
                    .with("actual", actual)
            }
        },
        GuestsError::InvalidPassword(reason) => match reason {
            InvalidPassword::Blank => Problem::rejected(refused::PASSWORD_BLANK, reason),
            InvalidPassword::TooLong { max, actual } => {
                Problem::rejected(refused::PASSWORD_TOO_LONG, reason)
                    .with("max", max)
                    .with("actual", actual)
            }
        },
        GuestsError::InvalidName(reason) => match reason {
            InvalidGuestName::Blank => Problem::rejected(refused::NAME_BLANK, reason),
            InvalidGuestName::ControlCharacter => {
                Problem::rejected(refused::NAME_CONTROL_CHARACTER, reason)
            }
            InvalidGuestName::TooLong { max, actual } => {
                Problem::rejected(refused::NAME_TOO_LONG, reason)
                    .with("max", max)
                    .with("actual", actual)
            }
        },
        GuestsError::InvalidEmail(reason) => Problem::rejected(refused::EMAIL_INVALID, reason),
        GuestsError::PasswordWrong => Problem::forbidden(refused::PASSWORD_WRONG, refusal),
        GuestsError::TriesHeldBack { wait } => {
            Problem::waiting(refused::TRIES_HELD_BACK, refusal, wait)
        }
        GuestsError::InvitationFull => Problem::refused(refused::INVITATION_FULL, refusal),
        GuestsError::NobodyMayJoin => Problem::rejected(refused::NOBODY_MAY_JOIN, refusal),
        GuestsError::SubjectClosed => Problem::refused(refused::SUBJECT_CLOSED, refusal),
        GuestsError::InvitationsForAuthors => {
            Problem::forbidden(refused::INVITATIONS_FOR_AUTHORS, refusal)
        }
        GuestsError::SubjectNotThere
        | GuestsError::InvitationNotThere
        | GuestsError::GuestNotThere => Problem::not_found(serving::NOT_FOUND, refusal),
        GuestsError::Authorizer(_)
        | GuestsError::Access(_)
        | GuestsError::Catalog(_)
        | GuestsError::Transaction(_)
        | GuestsError::Throttles(_)
        | GuestsError::Events(_)
        | GuestsError::GuestEvents(_) => Problem::unexpected(refusal),
    }
}
