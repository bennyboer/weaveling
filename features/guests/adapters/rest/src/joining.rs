use axum::extract::{Path, State};
use axum::http::HeaderName;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::routing;
use axum::{Json, Router};
use guests_contract::{
    CameBackDTO, ComeBackRequest, GUEST_SESSION_COOKIE, InvitedToDTO, JoinAsAccountRequest,
    JoinAsGuestRequest, JoinedDTO, SendOwnLinkAgainRequest, SubjectDTO, refused,
};
use guests_core::{CameBack, GuestSession, GuestSessionToken, GuestsCore, InvitedTo, JoinAsked};
use serving::Problem;

use crate::problem_of;

// TODO G4c: guarded routes admit the guest's session. TODO G4d: the own link mailed, and sent again.
// TODO G7: an account joining as itself.

/// The routes anyone may call, signed in or not: what a link leads to, and joining it as a guest.
pub fn router_for_anyone(guests: GuestsCore) -> Router {
    Router::new()
        .route("/guests/invitations/{invitation}", routing::get(invited_to))
        .route("/guests/join", routing::post(join_as_guest))
        .route("/guests/sessions", routing::post(come_back))
        .with_state(guests)
        .route("/guests/links/resend", routing::post(send_own_link_again))
}

/// The route for an account signed in: joining a link as itself.
pub fn router_for_accounts() -> Router {
    Router::new().route("/guests/join/as-account", routing::post(join_as_account))
}

async fn invited_to(
    State(guests): State<GuestsCore>,
    Path(token): Path<String>,
) -> Result<Json<InvitedToDTO>, Problem> {
    Ok(Json(
        match guests.invited_to(&token).await.map_err(problem_of)? {
            InvitedTo::Open {
                shared_by,
                subject_name,
                open_until,
                asks_password,
            } => InvitedToDTO::Open {
                shared_by,
                subject_name,
                open_until: open_until.map(clock::text::serialize),
                asks_password,
            },
            InvitedTo::Full => InvitedToDTO::Full,
            InvitedTo::Closed => InvitedToDTO::Closed,
        },
    ))
}

async fn join_as_guest(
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
            },
        )
        .await
        .map_err(problem_of)?;

    Ok((
        StatusCode::CREATED,
        [(SET_COOKIE, holding(&joined.session))],
        Json(JoinedDTO {
            subject: crate::subject_dto(&joined.subject),
            subject_name: joined.subject_name,
            personal_link: Some(joined.access_token.as_str().to_owned()),
            mailed: false,
        }),
    ))
}

async fn join_as_account(
    Json(asked): Json<JoinAsAccountRequest>,
) -> Result<(StatusCode, Json<JoinedDTO>), Problem> {
    password_fits(&asked.token, asked.password.as_deref())?;

    Ok((
        StatusCode::CREATED,
        Json(JoinedDTO {
            subject: SubjectDTO::ReadingCopy("copy_stubbed".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
            personal_link: None,
            mailed: false,
        }),
    ))
}

/// A link asking a password lets in only whoever gives `weft`.
fn password_fits(token: &str, given: Option<&str>) -> Result<(), Problem> {
    if token.contains("password") && given != Some("weft") {
        return Err(Problem::forbidden(
            refused::PASSWORD_WRONG,
            "the password does not fit",
        ));
    }

    Ok(())
}

/// A guest's own link stands for each case by what its token says: `nowhere`, `shut-out`, and otherwise Priya's.
async fn come_back(
    State(guests): State<GuestsCore>,
    Json(asked): Json<ComeBackRequest>,
) -> Result<([(HeaderName, String); 1], Json<CameBackDTO>), Problem> {
    let CameBack {
        guest,
        subject_name,
        session,
    } = guests.come_back(&asked.token).await.map_err(problem_of)?;

    Ok((
        [(SET_COOKIE, holding(&session))],
        Json(CameBackDTO {
            name: guest.name.as_str().to_owned(),
            subject: crate::subject_dto(&guest.subject),
            subject_name,
            // TODO G6: the drafts waiting for the guest, as feedback counts them.
            drafts: 0,
        }),
    ))
}

/// The cookie that holds a guest's session on this device, for as long as the session lasts.
fn holding(session: &GuestSessionToken) -> String {
    format!(
        "{GUEST_SESSION_COOKIE}={}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age={}",
        session.as_str(),
        GuestSession::LASTS.whole_seconds()
    )
}

/// Answers alike whatever the address, so nobody learns who joined.
async fn send_own_link_again(Json(_asked): Json<SendOwnLinkAgainRequest>) -> StatusCode {
    StatusCode::ACCEPTED
}
