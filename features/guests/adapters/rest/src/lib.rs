mod as_guest;
mod guest_sessions;
mod joining;
mod who_joined;

pub use guest_sessions::{RecognisingGuests, recognising};

use std::collections::BTreeMap;

use admission::Caller::{Anyone, Guest, SignedIn};
use admission::{RouteOptions, Routes, TimeLimit};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::Agent;
use guests_contract::{
    ForWhomDTO, ForgetCurrentRequest, ForgetMeRequest, GuestInvitationDTO, GuestsStatusResponse,
    InSubjectDTO, InvitationsOnQuery, IssuedInvitationResponse, KnownGuestDTO, KnownGuestsQuery,
    MakeGuestInvitationsRequest, MeantDTO, SubjectDTO, purpose, refused,
};
use guests_core::{
    Consent, GuestInvitationSummary, GuestsCore, GuestsError, InSubject, InvalidGuestName,
    InvalidPassword, InvalidPurpose, InvitationAsked, InvitedKnownGuest, InvitedPeople, KnownGuest,
    Meant, ProjectLink, ReadingCopyLink, SignedInGuest, Subject,
};
use serving::Problem;
use speech::Language;

/// The guests' routes: the invitations to a subject, joining as itself and what it joined, for an account signed in;
/// joining a link for anyone; and a guest's own session for the guest.
pub fn router(guests: GuestsCore) -> Routes {
    Routes::new()
        .route(
            "/guests/invitations",
            routing::get(invitations_on).post(issue),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/status",
            routing::get(status),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/invitations/{invitation}/mail",
            routing::post(mail_again),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/invitations/{invitation}/withdrawn",
            routing::post(withdraw),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests",
            routing::get(who_joined::guests_on),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/known",
            routing::get(known_guests),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/known/{known}",
            routing::delete(forget_known_guest),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/known/{known}/entirely",
            routing::delete(forget_known_guest_entirely),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/{guest}/shut-out",
            routing::put(who_joined::shut_out).delete(who_joined::let_back_in),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/{guest}/link",
            routing::post(who_joined::send_link_again),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/join/as-account",
            routing::post(joining::join_as_account),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/joined",
            routing::get(joining::joined_by_account),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/invited-to",
            routing::post(joining::invited_to),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/join",
            routing::post(joining::join_as_guest),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/sessions",
            routing::post(joining::come_back),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/sessions/once",
            routing::post(joining::sign_in_once),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/links/resend",
            routing::post(joining::send_own_link_again),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/sessions/current",
            routing::get(guest_sessions::signed_in_guest).delete(guest_sessions::end_session),
            RouteOptions {
                admitted: &[Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/current/name",
            routing::put(as_guest::rename),
            RouteOptions {
                admitted: &[Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/current/link",
            routing::post(as_guest::send_own_link),
            RouteOptions {
                admitted: &[Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/current",
            routing::delete(forget_me),
            RouteOptions {
                admitted: &[Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/forget",
            routing::post(forget_by_link),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/guests/current/consents/{purpose}",
            routing::put(as_guest::give_consent),
            RouteOptions {
                admitted: &[Guest],
                limit: TimeLimit::default(),
            },
        )
        .with_state(guests)
}

async fn invitations_on(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<InvitationsOnQuery>,
) -> Result<Json<Vec<GuestInvitationDTO>>, Problem> {
    let listed = guests
        .invitations_on(&to_subject(asked.subject), &agent)
        .await
        .map_err(to_problem)?;

    Ok(Json(crate::to_dtos(&guests, &listed).await?))
}

async fn issue(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Json(asked): Json<MakeGuestInvitationsRequest>,
) -> Result<(StatusCode, Json<Vec<IssuedInvitationResponse>>), Problem> {
    let subject = to_subject(asked.subject);
    let (status, issued) = match asked.for_whom {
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
                .map_err(to_problem)?;
            (
                StatusCode::CREATED,
                vec![IssuedInvitationResponse {
                    invitation: to_dto(&issued, None),
                }],
            )
        }
        ForWhomDTO::People {
            emails,
            language,
            known,
        } => {
            issued_for_people(
                &guests,
                &subject,
                &emails,
                &known,
                asked.password,
                crate::language_or_english(language.as_deref()),
                &agent,
            )
            .await?
        }
    };

    Ok((status, Json(issued)))
}

/// The language a mail goes out in: the one the request tells, or English where it tells none Weaveling speaks.
fn language_or_english(language: Option<&str>) -> Language {
    language.and_then(Language::told).unwrap_or_default()
}

/// The links of their own made for the people invited, or kept for them, as listed;
/// none yet, and accepted, for a subject not heard of yet, whose people are invited once it is.
async fn issued_for_people(
    guests: &GuestsCore,
    subject: &Subject,
    emails: &[String],
    known: &[String],
    password: Option<String>,
    language: Language,
    agent: &Agent,
) -> Result<(StatusCode, Vec<IssuedInvitationResponse>), Problem> {
    let InvitedPeople::Issued(invited) = guests
        .invite_people(subject, emails, known, password.as_deref(), language, agent)
        .await
        .map_err(to_problem)?
    else {
        return Ok((StatusCode::ACCEPTED, Vec::new()));
    };

    Ok((
        StatusCode::CREATED,
        crate::to_dtos(guests, &invited)
            .await?
            .into_iter()
            .map(|invitation| IssuedInvitationResponse { invitation })
            .collect(),
    ))
}

/// The invitations as owners and authors find them listed, each made for a known guest whose address
/// may not be told shown by the name that known guest last gave.
async fn to_dtos(
    guests: &GuestsCore,
    invitations: &[GuestInvitationSummary],
) -> Result<Vec<GuestInvitationDTO>, Problem> {
    let mut listed = Vec::with_capacity(invitations.len());
    for invitation in invitations {
        let name = if let Meant::ForAccount(account) = &invitation.meant {
            guests.name_of_account(account).await.map_err(to_problem)?
        } else if let Some(known) = crate::known_without_address(invitation) {
            guests
                .name_of_known_guest(&known.known)
                .await
                .map_err(to_problem)?
        } else {
            None
        };
        listed.push(crate::to_dto(invitation, name));
    }

    Ok(listed)
}

async fn mail_again(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Path(invitation): Path<String>,
) -> Result<StatusCode, Problem> {
    guests
        .mail_again(&invitation, &agent)
        .await
        .map_err(to_problem)?;

    Ok(StatusCode::NO_CONTENT)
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
        .map_err(to_problem)?;

    Ok(StatusCode::NO_CONTENT)
}

fn to_subject(subject: SubjectDTO) -> Subject {
    match subject {
        SubjectDTO::ReadingCopy(copy) => Subject::ReadingCopy(ReadingCopyLink::from(copy.as_str())),
    }
}

fn to_subject_dto(subject: &Subject) -> SubjectDTO {
    match subject {
        Subject::ReadingCopy(copy) => SubjectDTO::ReadingCopy(copy.to_string()),
    }
}

/// An invitation as owners and authors find it listed; one made for a known guest whose address may not be told
/// is shown by the name given, never by the address.
fn to_dto(invitation: &GuestInvitationSummary, name: Option<String>) -> GuestInvitationDTO {
    GuestInvitationDTO {
        id: invitation.id.to_string(),
        meant: match &invitation.meant {
            Meant::ForAnyone { purpose, at_most } => MeantDTO::Anyone {
                purpose: purpose.as_str().to_owned(),
                at_most: *at_most,
            },
            Meant::ForAddress(email) => match crate::known_without_address(invitation) {
                Some(_) => MeantDTO::KnownGuest { name },
                None => MeantDTO::Address {
                    email: email.as_str().to_owned(),
                    known: invitation.known.is_some(),
                },
            },
            Meant::ForAccount(_) => MeantDTO::Account { name },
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

/// The known guest an invitation was made for, where their address may not be told.
fn known_without_address(invitation: &GuestInvitationSummary) -> Option<&InvitedKnownGuest> {
    invitation
        .known
        .as_ref()
        .filter(|known| !known.address_told)
}

fn to_problem(refusal: GuestsError) -> Problem {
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
        GuestsError::LimitReached(reached) => {
            Problem::limit_reached(refused::LIMIT_REACHED, reached, reached.most)
        }
        GuestsError::NobodyMayJoin => Problem::rejected(refused::NOBODY_MAY_JOIN, refusal),
        GuestsError::NotForAnAddress => Problem::refused(refused::NOT_FOR_AN_ADDRESS, refusal),
        GuestsError::TooManyPeople { max, actual } => {
            Problem::rejected(refused::TOO_MANY_PEOPLE, refusal)
                .with("max", max)
                .with("actual", actual)
        }
        GuestsError::SubjectClosed => Problem::refused(refused::SUBJECT_CLOSED, refusal),
        GuestsError::InvitationsForAuthors => {
            Problem::forbidden(refused::INVITATIONS_FOR_AUTHORS, refusal)
        }
        GuestsError::SubjectNotThere
        | GuestsError::InvitationNotThere
        | GuestsError::GuestNotThere
        | GuestsError::NotKnownToProject => Problem::not_found(serving::NOT_FOUND, refusal),
        GuestsError::Authorizer(_)
        | GuestsError::Access(_)
        | GuestsError::AccountNames(_)
        | GuestsError::Projects(_)
        | GuestsError::ReadingCopies(_)
        | GuestsError::Catalog(_)
        | GuestsError::Transaction(_)
        | GuestsError::Throttles(_)
        | GuestsError::Blocks(_)
        | GuestsError::Tombstones(_)
        | GuestsError::Events(_)
        | GuestsError::GuestEvents(_)
        | GuestsError::KnownProjectGuestEvents(_)
        | GuestsError::InvalidId(_) => Problem::unexpected(refusal),
    }
}

/// The known guests of a project, for its owners and authors: around a subject of it, each standing in it or not,
/// or of the project itself, before any copy of it is made.
async fn known_guests(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<KnownGuestsQuery>,
) -> Result<Json<Vec<KnownGuestDTO>>, Problem> {
    let known = match asked {
        KnownGuestsQuery::Around(around) => {
            guests
                .known_guests_around(&crate::to_subject(around.subject), &agent)
                .await
        }
        KnownGuestsQuery::OfProject(of) => {
            guests
                .known_guests_of_project(&ProjectLink::from(of.project.as_str()), &agent)
                .await
        }
    }
    .map_err(to_problem)?;

    Ok(Json(crate::to_known_guest_dtos(&guests, known).await?))
}

/// Known guests as owners and authors find them listed, each with the names of the copies they joined.
async fn to_known_guest_dtos(
    guests: &GuestsCore,
    known: Vec<KnownGuest>,
) -> Result<Vec<KnownGuestDTO>, Problem> {
    let mut names = BTreeMap::new();
    for subject in known.iter().flat_map(|known| &known.subjects) {
        if !names.contains_key(subject) {
            let name = guests.subject_name(subject).await.map_err(to_problem)?;
            names.insert(subject.clone(), name);
        }
    }
    let mut listed = Vec::new();
    for known in known {
        let copies = known
            .subjects
            .iter()
            .filter_map(|subject| names.get(subject).cloned())
            .collect();
        listed.push(KnownGuestDTO {
            id: known.id.to_string(),
            name: known.name,
            with_account: known.with_account,
            copies,
            last_contacted_at: clock::text::serialize(known.last_contacted_at),
            invited_address: known.invited_address.map(|email| email.as_str().to_owned()),
            in_subject: known.in_subject.map(|standing| match standing {
                InSubject::Invited => InSubjectDTO::Invited,
                InSubject::Joined => InSubjectDTO::Joined,
            }),
        });
    }

    Ok(listed)
}

/// Forgets a known guest, for an owner or an author of their project.
/// Their guests keep reading where they joined.
async fn forget_known_guest(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Path(known): Path<String>,
) -> Result<StatusCode, Problem> {
    guests
        .forget_known_guest(&known, &agent)
        .await
        .map_err(to_problem)?;

    Ok(StatusCode::NO_CONTENT)
}

/// Forgets a known guest and their guests, for an owner or an author of their project,
/// as if they had asked to be forgotten: their sessions end and their drafts are dropped.
async fn forget_known_guest_entirely(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Path(known): Path<String>,
) -> Result<StatusCode, Problem> {
    guests
        .forget_known_guest_entirely(&known, &agent)
        .await
        .map_err(to_problem)?;

    Ok(StatusCode::NO_CONTENT)
}

/// Forgets the guest signed in, as every guest they joined the project as, and whom it knows them as.
/// Where asked, what they submitted keeps its place but loses its words.
async fn forget_me(
    State(guests): State<GuestsCore>,
    Extension(here): Extension<SignedInGuest>,
    Query(asked): Query<ForgetCurrentRequest>,
) -> Result<StatusCode, Problem> {
    guests
        .forget_me(&here.guest, &here.joined, asked.delete_comments)
        .await
        .map_err(to_problem)?;

    Ok(StatusCode::NO_CONTENT)
}

/// Forgets whoever a guest invitation mail was meant for, by the token of its link.
/// Where asked, the project is also kept from inviting their address again,
/// and what they submitted keeps its place but loses its words.
async fn forget_by_link(
    State(guests): State<GuestsCore>,
    Json(link): Json<ForgetMeRequest>,
) -> Result<StatusCode, Problem> {
    guests
        .forget_by_invitation_token(&link.token, link.block, link.delete_comments)
        .await
        .map_err(to_problem)?;

    Ok(StatusCode::NO_CONTENT)
}

/// The consent a purpose names, as [`purpose`] names them; none for a purpose there is not.
fn to_consent(named: &str) -> Option<Consent> {
    match named {
        purpose::MENTIONS_BY_MAIL => Some(Consent::MentionsByMail),
        purpose::INVITE_AGAIN => Some(Consent::InviteAgain),
        _ => None,
    }
}

/// The purpose a consent is named by, as [`purpose`] names them.
fn to_purpose(consent: Consent) -> &'static str {
    match consent {
        Consent::MentionsByMail => purpose::MENTIONS_BY_MAIL,
        Consent::InviteAgain => purpose::INVITE_AGAIN,
    }
}
