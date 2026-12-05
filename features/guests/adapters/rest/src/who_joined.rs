use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use eventsourcing::Agent;
use guests_contract::{InvitationsOnQuery, JoinedGuestDTO};
use guests_core::GuestsCore;
use serving::Problem;

use crate::problem_of;

/// Who joined a subject, for an owner or an author of its project, the first to join first.
pub(crate) async fn guests_on(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<InvitationsOnQuery>,
) -> Result<Json<Vec<JoinedGuestDTO>>, Problem> {
    let joined = guests
        .guests_on(&crate::subject_of(asked.subject), &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(
        joined
            .into_iter()
            .map(|joined| JoinedGuestDTO {
                guest: joined.guest.to_string(),
                name: joined.name,
                with_account: joined.with_account,
                left_email: joined.left_email,
                through: joined.through.as_str().to_owned(),
                joined_at: clock::text::serialize(joined.joined_at),
                shut_out_at: None,
            })
            .collect(),
    ))
}

/// Shuts a guest out of the subject they joined.
// TODO G8c: shutting out, for owners and authors of the subject's project.
pub(crate) async fn shut_out(Path(_guest): Path<String>) -> StatusCode {
    StatusCode::NO_CONTENT
}

/// Lets a guest shut out back in.
// TODO G8c: letting back in, for owners and authors of the subject's project.
pub(crate) async fn let_back_in(Path(_guest): Path<String>) -> StatusCode {
    StatusCode::NO_CONTENT
}
