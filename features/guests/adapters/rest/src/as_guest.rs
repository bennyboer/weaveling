use axum::Json;
use axum::http::StatusCode;
use guests_contract::RenameGuestRequest;
use guests_core::{GuestName, GuestsError};
use serving::Problem;

use crate::problem_of;

/// The guest goes by another name from now on; a name that is none is refused as on joining.
// TODO G5e: the name kept, on the guest and in the list.
pub(crate) async fn rename(Json(asked): Json<RenameGuestRequest>) -> Result<StatusCode, Problem> {
    GuestName::new(&asked.name)
        .map_err(GuestsError::from)
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

/// The guest's own link sent to them again, to the address they joined with.
// TODO G5e: a new access token drawn and mailed, the one before letting nobody in.
pub(crate) async fn send_own_link() -> StatusCode {
    StatusCode::ACCEPTED
}
