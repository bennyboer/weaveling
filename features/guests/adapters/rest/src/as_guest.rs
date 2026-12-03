use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use guests_contract::RenameGuestRequest;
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

/// The guest's own link sent to them again, to the address they joined with; nothing mailed where they left none.
pub(crate) async fn send_own_link(
    State(guests): State<GuestsCore>,
    Extension(here): Extension<SignedInGuest>,
) -> Result<StatusCode, Problem> {
    guests
        .send_own_link_to(&here.guest)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::ACCEPTED)
}
