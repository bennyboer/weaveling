mod as_guest;
mod guest_sessions;
mod joining;

pub use guest_sessions::RecognisingGuests;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::middleware;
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

/// The routes for an account signed in: the invitations to a subject, and joining a link as itself.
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
        .route(
            "/guests/join/as-account",
            routing::post(joining::join_as_account),
        )
        .with_state(guests)
}

/// The routes anyone may call, signed in or not: what a link leads to, joining it as a guest,
/// coming back, and having one's own link sent again; and those for a guest signed in through a session.
pub fn router_for_anyone(guests: GuestsCore) -> Router {
    Router::new()
        .route(
            "/guests/invitations/{invitation}",
            routing::get(joining::invited_to),
        )
        .route("/guests/join", routing::post(joining::join_as_guest))
        .route("/guests/sessions", routing::post(joining::come_back))
        .route(
            "/guests/links/resend",
            routing::post(joining::send_own_link_again),
        )
        .with_state(guests.clone())
        .merge(router_for_guests(guests))
}

/// The routes for a guest signed in through a session: who is signed in, ending the session,
/// the name they go by, and their own link sent to them again.
fn router_for_guests(guests: GuestsCore) -> Router {
    Router::new()
        .route(
            "/guests/sessions/current",
            routing::get(guest_sessions::signed_in_guest).delete(guest_sessions::end_session),
        )
        .route("/guests/current/name", routing::put(as_guest::rename))
        .route(
            "/guests/current/link",
            routing::post(as_guest::send_own_link),
        )
        .with_state(guests.clone())
        .layer(middleware::from_fn_with_state(
            guests,
            guest_sessions::admitting_only_guests,
        ))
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
        GuestsError::NoSession => Problem::unauthorized(refused::NO_SESSION, refusal),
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
