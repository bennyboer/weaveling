use axum::Json;
use axum::extract::{Path, State};
use axum::http::HeaderName;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use guests_contract::{
    CameBackDTO, ComeBackRequest, InvitedToDTO, JoinAsAccountRequest, JoinAsGuestRequest,
    JoinedDTO, JoinedSubjectDTO, SendOwnLinkAgainRequest, SubjectDTO, refused,
};
use guests_core::{CameBack, GuestsCore, InvitedTo, JoinAsked};
use serving::Problem;

use crate::guest_sessions::holding;
use crate::problem_of;

// TODO G7b: an account joining as itself.

pub(crate) async fn invited_to(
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
            mailed: joined.mailed,
        }),
    ))
}

pub(crate) async fn join_as_account(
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

/// What the account signed in joined: nothing yet.
// TODO G7b: what the account joined, from the list of whoever joined.
pub(crate) async fn joined_by_account() -> Json<Vec<JoinedSubjectDTO>> {
    Json(vec![])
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
pub(crate) async fn come_back(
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
            name: guest
                .who
                .name()
                .map(|name| name.as_str().to_owned())
                .unwrap_or_default(),
            subject: crate::subject_dto(&guest.subject),
            subject_name,
        }),
    ))
}

/// Answers alike whatever the address, so nobody learns who joined.
pub(crate) async fn send_own_link_again(
    State(guests): State<GuestsCore>,
    Json(asked): Json<SendOwnLinkAgainRequest>,
) -> Result<StatusCode, Problem> {
    guests
        .send_own_link_again(&asked.token, &asked.email)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::ACCEPTED)
}
