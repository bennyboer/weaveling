use axum::extract::Path;
use axum::http::StatusCode;
use axum::routing;
use axum::{Json, Router};
use guests_contract::{
    InvitedToDTO, JoinAsAccountRequest, JoinAsGuestRequest, JoinedDTO, SubjectDTO, refused,
};
use serving::Problem;

// TODO G4: what a link leads to, and joining through it, answered from the invitation, its subject and the guest,
// with the password checked, the tries held back, the limit kept and the guest's own link drawn and mailed.

/// The routes anyone may call, signed in or not: what a link leads to, and joining it as a guest.
pub fn router_for_anyone() -> Router {
    Router::new()
        .route("/guests/invited/{token}", routing::get(invited_to))
        .route("/guests/joined", routing::post(join_as_guest))
}

/// The route for an account signed in: joining a link as itself.
pub fn router_for_accounts() -> Router {
    Router::new().route("/guests/joined/as-account", routing::post(join_as_account))
}

/// A link stands for each case by what its token says: `full`, `closed`, `nowhere`,
/// asking a password where it holds `password`, and otherwise open.
async fn invited_to(Path(token): Path<String>) -> Result<Json<InvitedToDTO>, Problem> {
    match token.as_str() {
        "full" => Ok(Json(InvitedToDTO::Full)),
        "closed" => Ok(Json(InvitedToDTO::Closed)),
        "nowhere" => Err(Problem::not_found(
            serving::NOT_FOUND,
            "the link leads nowhere",
        )),
        _ => Ok(Json(InvitedToDTO::Open {
            shared_by: Some("Ada Lindqvist".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
            open_until: None,
            asks_password: token.contains("password"),
        })),
    }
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
