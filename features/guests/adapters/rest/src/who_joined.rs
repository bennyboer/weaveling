use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use guests_contract::{InvitationsOnQuery, JoinedGuestDTO};

/// Who joined a subject, for its owners and authors: nobody yet.
// TODO G8b: who joined, from the list of whoever joined.
pub(crate) async fn guests_on(
    Query(_asked): Query<InvitationsOnQuery>,
) -> Json<Vec<JoinedGuestDTO>> {
    Json(vec![])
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
