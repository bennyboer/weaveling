use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use guests_contract::{ConsentRequest, RenameGuestRequest, purpose};
use guests_core::{GuestsCore, SignedInGuest};
use serving::Problem;

use crate::problem_of;

/// The guest goes by another name from now on; a name that is none is refused as on joining.
pub(crate) async fn rename(
    State(guests): State<GuestsCore>,
    Extension(here): Extension<SignedInGuest>,
    Json(asked): Json<RenameGuestRequest>,
) -> Result<StatusCode, Problem> {
    guests
        .rename_guest(&here.guest, &asked.name)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

/// Whether the guest consents to a purpose, from now on; a purpose there is not is not found.
pub(crate) async fn give_consent(
    State(guests): State<GuestsCore>,
    Extension(here): Extension<SignedInGuest>,
    Path(purpose): Path<String>,
    Json(asked): Json<ConsentRequest>,
) -> Result<StatusCode, Problem> {
    if purpose == purpose::INVITE_AGAIN {
        // TODO G12b: the guests keep no consent to be invited again yet, so nothing is kept
        return Ok(StatusCode::NO_CONTENT);
    }
    let Some(consent) = crate::consent_named(&purpose) else {
        return Err(Problem::not_found(
            serving::NOT_FOUND,
            "there is no such purpose to consent to",
        ));
    };
    guests
        .consent(
            &here.guest,
            &here.joined.project,
            &here.joined.who,
            consent,
            asked.given,
        )
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

/// The guest's own link sent to them again, to the address they joined with; nothing mailed where they left none.
pub(crate) async fn send_own_link(
    State(guests): State<GuestsCore>,
    Extension(here): Extension<SignedInGuest>,
) -> Result<StatusCode, Problem> {
    guests.send_own_link_to(&here).await.map_err(problem_of)?;

    Ok(StatusCode::ACCEPTED)
}
