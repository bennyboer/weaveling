use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing;
use axum::{Json, Router};
use guests_contract::{
    CameBackDTO, ComeBackRequest, InvitedToDTO, JoinAsAccountRequest, JoinAsGuestRequest,
    JoinedDTO, SendOwnLinkAgainRequest, SubjectDTO, refused,
};
use guests_core::{GuestsCore, InvitedTo};
use serving::Problem;

use crate::problem_of;

// TODO G4b: joining through a link, answered from the invitation and the guest,
// with the password checked, the tries held back, the limit kept and the guest's own link drawn.
// TODO G4c: coming back through a guest's own link. TODO G4d: the own link mailed, and sent again.

/// The routes anyone may call, signed in or not: what a link leads to, and joining it as a guest.
pub fn router_for_anyone(guests: GuestsCore) -> Router {
    Router::new()
        .route("/guests/invited/{token}", routing::get(invited_to))
        .with_state(guests)
        .route("/guests/joined", routing::post(join_as_guest))
        .route("/guests/back", routing::post(come_back))
        .route("/guests/own-link/sent", routing::post(send_own_link_again))
}

/// The route for an account signed in: joining a link as itself.
pub fn router_for_accounts() -> Router {
    Router::new().route("/guests/joined/as-account", routing::post(join_as_account))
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
    Json(asked): Json<JoinAsGuestRequest>,
) -> Result<(StatusCode, Json<JoinedDTO>), Problem> {
    if asked.name.trim().is_empty() {
        return Err(Problem::rejected(
            refused::NAME_BLANK,
            "a guest gives a name",
        ));
    }
    password_fits(&asked.token, asked.password.as_deref())?;

    Ok((
        StatusCode::CREATED,
        Json(JoinedDTO {
            subject: SubjectDTO::ReadingCopy("copy_stubbed".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
            personal_link: Some("stubbed-personal-link".to_owned()),
            mailed: asked.email.is_some(),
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
async fn come_back(Json(asked): Json<ComeBackRequest>) -> Result<Json<CameBackDTO>, Problem> {
    match asked.token.as_str() {
        "nowhere" => Err(Problem::not_found(
            serving::NOT_FOUND,
            "the link leads nowhere",
        )),
        "shut-out" => Err(Problem::forbidden(
            refused::SHUT_OUT,
            "the guest was shut out",
        )),
        _ => Ok(Json(CameBackDTO {
            name: "Priya".to_owned(),
            subject: SubjectDTO::ReadingCopy("copy_stubbed".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
            drafts: 2,
        })),
    }
}

/// Answers alike whatever the address, so nobody learns who joined.
async fn send_own_link_again(Json(_asked): Json<SendOwnLinkAgainRequest>) -> StatusCode {
    StatusCode::ACCEPTED
}
