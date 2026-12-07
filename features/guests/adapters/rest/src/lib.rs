mod as_guest;
mod guest_sessions;
mod joining;
mod who_joined;

pub use guest_sessions::{RecognisingGuests, recognising};

use admitting::Caller::{Anyone, Guest, SignedIn};
use admitting::Routes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::Agent;
use guests_contract::{
    ForWhomDTO, GuestInvitationDTO, GuestsStatusResponse, InvitationsOnQuery,
    IssuedInvitationResponse, MailedResponse, MakeGuestInvitationsRequest, MeantDTO, SubjectDTO,
    refused,
};
use guests_core::{
    GuestInvitationSummary, GuestsCore, GuestsError, InvalidGuestName, InvalidPassword,
    InvalidPurpose, InvitationAsked, Meant, ReadingCopyLink, Subject,
};
use serving::Problem;

/// The guests' routes: the invitations to a subject, joining as itself and what it joined, for an account signed in;
/// joining a link for anyone; and a guest's own session for the guest.
pub fn router(guests: GuestsCore) -> Routes {
    Routes::new()
        .route(
            "/guests/invitations",
            routing::get(invitations_on).post(issue),
            &[SignedIn],
        )
        .route("/guests/status", routing::get(status), &[SignedIn])
        .route(
            "/guests/invitations/{invitation}/mail",
            routing::post(mail_again),
            &[SignedIn],
        )
        .route(
            "/guests/invitations/{invitation}/withdrawn",
            routing::post(withdraw),
            &[SignedIn],
        )
        .route("/guests", routing::get(who_joined::guests_on), &[SignedIn])
        .route(
            "/guests/{guest}/shut-out",
            routing::put(who_joined::shut_out).delete(who_joined::let_back_in),
            &[SignedIn],
        )
        .route(
            "/guests/join/as-account",
            routing::post(joining::join_as_account),
            &[SignedIn],
        )
        .route(
            "/guests/joined",
            routing::get(joining::joined_by_account),
            &[SignedIn],
        )
        .route(
            "/guests/invitations/{invitation}",
            routing::get(joining::invited_to),
            &[Anyone],
        )
        .route(
            "/guests/join",
            routing::post(joining::join_as_guest),
            &[Anyone],
        )
        .route(
            "/guests/sessions",
            routing::post(joining::come_back),
            &[Anyone],
        )
        .route(
            "/guests/links/resend",
            routing::post(joining::send_own_link_again),
            &[Anyone],
        )
        .route(
            "/guests/sessions/current",
            routing::get(guest_sessions::signed_in_guest).delete(guest_sessions::end_session),
            &[Guest],
        )
        .route(
            "/guests/current/name",
            routing::put(as_guest::rename),
            &[Guest],
        )
        .route(
            "/guests/current/link",
            routing::post(as_guest::send_own_link),
            &[Guest],
        )
        .with_state(guests)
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
    Json(asked): Json<MakeGuestInvitationsRequest>,
) -> Result<(StatusCode, Json<Vec<IssuedInvitationResponse>>), Problem> {
    let subject = subject_of(asked.subject);
    let issued = match asked.for_whom {
        ForWhomDTO::Anyone { purpose, at_most } => {
            let issued = guests
                .issue(
                    &subject,
                    InvitationAsked {
                        purpose,
                        at_most,
                        password: asked.password,
                    },
                    &agent,
                )
                .await
                .map_err(problem_of)?;
            vec![IssuedInvitationResponse {
                invitation: to_dto(&issued),
                mailed: None,
            }]
        }
        ForWhomDTO::Addresses { emails } => {
            issued_for_addresses(&guests, &subject, emails, asked.password, &agent).await?
        }
    };

    Ok((StatusCode::CREATED, Json(issued)))
}

// TODO G10b: issue every invitation in one transaction, each for its address, and mail it; refuse more than
// MOST_ADDRESSES_AT_ONCE; mail the same link again to an address whose invitation still works.
// Until `Issuing` knows addresses (`Meant::ForAddress`), the purpose stands in for the address here.
async fn issued_for_addresses(
    guests: &GuestsCore,
    subject: &Subject,
    emails: Vec<String>,
    password: Option<String>,
    agent: &Agent,
) -> Result<Vec<IssuedInvitationResponse>, Problem> {
    let mut issued = Vec::with_capacity(emails.len());
    for email in emails {
        let made = guests
            .issue(
                subject,
                InvitationAsked {
                    purpose: email.clone(),
                    at_most: Some(1),
                    password: password.clone(),
                },
                agent,
            )
            .await
            .map_err(problem_of)?;
        issued.push(IssuedInvitationResponse {
            invitation: GuestInvitationDTO {
                meant: MeantDTO::Address { email },
                ..to_dto(&made)
            },
            mailed: Some(false),
        });
    }

    Ok(issued)
}

// TODO G10b: mail the invitation's link again to the address it was made for, while nobody joined through it,
// for an owner or an author of its project, counted in the hour's cap; refuse a link made for no address.
async fn mail_again(Path(_invitation): Path<String>) -> Json<MailedResponse> {
    Json(MailedResponse { mailed: false })
}

async fn status(State(guests): State<GuestsCore>) -> Json<GuestsStatusResponse> {
    Json(GuestsStatusResponse {
        mails: guests.mails_guests(),
    })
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
        meant: match &invitation.meant {
            Meant::ForAnyone { purpose, at_most } => MeantDTO::Anyone {
                purpose: purpose.as_str().to_owned(),
                at_most: *at_most,
            },
            Meant::ForAddress(email) => MeantDTO::Address {
                email: email.as_str().to_owned(),
            },
        },
        token: invitation
            .stands()
            .then(|| invitation.token.as_str().to_owned()),
        joined: invitation.joined,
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
        GuestsError::AlreadyMember => Problem::refused(refused::ALREADY_MEMBER, refusal),
        GuestsError::ShutOut => Problem::forbidden(refused::SHUT_OUT, refusal),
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
