use axum::extract::State;
use axum::http::HeaderName;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::{Extension, Json};
use eventsourcing::Agent;
use guests_contract::{
    CameBackDTO, ComeBackRequest, InvitedToDTO, InvitedToRequest, JoinAsAccountRequest,
    JoinAsGuestRequest, JoinedDTO, JoinedSubjectDTO, SendOwnLinkAgainRequest,
};
use guests_core::{CameBack, GuestsCore, InvitedTo, JoinAsked, JoinedAsAccount};
use serving::Problem;
use speech::Language;

pub(crate) async fn invited_to(
    State(guests): State<GuestsCore>,
    following: Option<Extension<Agent>>,
    Json(link): Json<InvitedToRequest>,
) -> Result<Json<InvitedToDTO>, Problem> {
    let following = following.map(|Extension(agent)| agent);

    Ok(Json(
        match guests
            .invited_to(&link.token, following.as_ref())
            .await
            .map_err(crate::to_problem)?
        {
            InvitedTo::AlreadyMember { project, subject } => InvitedToDTO::AlreadyMember {
                project: project.to_string(),
                subject: crate::to_subject_dto(&subject),
            },
            InvitedTo::Open {
                shared_by,
                subject_name,
                open_until,
                asks_password,
                email,
                for_account,
            } => InvitedToDTO::Open {
                shared_by,
                subject_name,
                open_until: open_until.map(clock::text::serialize),
                asks_password,
                email: email.map(|email| email.to_string()),
                for_account,
            },
            InvitedTo::Full => InvitedToDTO::Full,
            InvitedTo::Closed => InvitedToDTO::Closed,
        },
    ))
}

pub(crate) async fn join_as_guest(
    State(guests): State<GuestsCore>,
    Json(asked): Json<JoinAsGuestRequest>,
) -> Result<(StatusCode, [(HeaderName, String); 1], Json<JoinedDTO>), Problem> {
    let joined = guests
        .join_as_guest(
            &asked.token,
            JoinAsked {
                name: asked.name,
                email: asked.email,
                password: asked.password,
                consents: asked
                    .consents
                    .iter()
                    .filter_map(|named| crate::to_consent(named))
                    .collect(),
                language: asked.language.as_deref().and_then(Language::told),
            },
        )
        .await
        .map_err(crate::to_problem)?;

    Ok((
        StatusCode::CREATED,
        [(
            SET_COOKIE,
            crate::guest_sessions::to_session_cookie(&joined.session),
        )],
        Json(JoinedDTO {
            subject: crate::to_subject_dto(&joined.subject),
            subject_name: joined.subject_name,
            personal_link: Some(joined.access_token.as_str().to_owned()),
            mailed: joined.mailed,
        }),
    ))
}

pub(crate) async fn join_as_account(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Json(asked): Json<JoinAsAccountRequest>,
) -> Result<(StatusCode, Json<JoinedDTO>), Problem> {
    let Agent::Account(account) = agent else {
        return Err(Problem::unauthorized(
            admitting::NOT_SIGNED_IN,
            "only an account joins as itself",
        ));
    };
    let JoinedAsAccount {
        subject,
        subject_name,
    } = guests
        .join_as_account(&asked.token, &account, asked.password.as_deref())
        .await
        .map_err(crate::to_problem)?;

    Ok((
        StatusCode::CREATED,
        Json(JoinedDTO {
            subject: crate::to_subject_dto(&subject),
            subject_name,
            personal_link: None,
            mailed: false,
        }),
    ))
}

/// What the account signed in joined as itself, the latest first.
pub(crate) async fn joined_by_account(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
) -> Result<Json<Vec<JoinedSubjectDTO>>, Problem> {
    let Agent::Account(account) = agent else {
        return Err(Problem::unauthorized(
            admitting::NOT_SIGNED_IN,
            "only an account joins as itself",
        ));
    };
    let joined = guests
        .joined_by(&account)
        .await
        .map_err(crate::to_problem)?;

    Ok(Json(
        joined
            .into_iter()
            .map(|joined| JoinedSubjectDTO {
                subject: crate::to_subject_dto(&joined.subject),
                subject_name: joined.subject_name,
                work_name: joined.work_name,
                shared_by: joined.shared_by,
                open_until: joined.open_until.map(clock::text::serialize),
                joined_at: clock::text::serialize(joined.joined_at),
            })
            .collect(),
    ))
}

/// The guest whose own link ends with the token, come back, with a session begun on this device:
/// who they are, and what they read.
pub(crate) async fn come_back(
    State(guests): State<GuestsCore>,
    Json(asked): Json<ComeBackRequest>,
) -> Result<([(HeaderName, String); 1], Json<CameBackDTO>), Problem> {
    let came_back = guests
        .come_back(&asked.token)
        .await
        .map_err(crate::to_problem)?;

    Ok(crate::joining::to_response(came_back))
}

/// Signs a guest in once through a one-time token a mail carried, as that guest: who they are, and what they read.
pub(crate) async fn sign_in_once(
    State(guests): State<GuestsCore>,
    Json(asked): Json<ComeBackRequest>,
) -> Result<([(HeaderName, String); 1], Json<CameBackDTO>), Problem> {
    let came_back = guests
        .sign_in_once(&asked.token)
        .await
        .map_err(crate::to_problem)?;

    Ok(crate::joining::to_response(came_back))
}

/// A guest come back, as answered: the cookie of their session, who they are, and what they read.
fn to_response(came_back: CameBack) -> ([(HeaderName, String); 1], Json<CameBackDTO>) {
    let CameBack {
        guest,
        subject_name,
        session,
    } = came_back;

    (
        [(
            SET_COOKIE,
            crate::guest_sessions::to_session_cookie(&session),
        )],
        Json(CameBackDTO {
            name: guest
                .who
                .name()
                .map(|name| name.as_str().to_owned())
                .unwrap_or_default(),
            subject: crate::to_subject_dto(&guest.subject),
            subject_name,
        }),
    )
}

/// Answers alike whatever the address, so nobody learns who joined.
pub(crate) async fn send_own_link_again(
    State(guests): State<GuestsCore>,
    Json(asked): Json<SendOwnLinkAgainRequest>,
) -> Result<StatusCode, Problem> {
    guests
        .send_own_link_again(&asked.token, &asked.email)
        .await
        .map_err(crate::to_problem)?;

    Ok(StatusCode::ACCEPTED)
}
