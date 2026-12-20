use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use eventsourcing::Agent;
use guests_contract::{InvitationsOnQuery, JoinedGuestDTO, MailedResponse, ThroughDTO};
use guests_core::{GuestsCore, Through};
use serving::Problem;

/// Who joined a subject, for an owner or an author of its project, the first to join first.
pub(crate) async fn guests_on(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<InvitationsOnQuery>,
) -> Result<Json<Vec<JoinedGuestDTO>>, Problem> {
    let joined = guests
        .guests_on(&crate::to_subject(asked.subject), &agent)
        .await
        .map_err(crate::to_problem)?;

    Ok(Json(
        joined
            .into_iter()
            .map(|joined| JoinedGuestDTO {
                guest: joined.guest.to_string(),
                name: joined.name,
                with_account: joined.with_account,
                left_email: joined.left_email,
                through: match &joined.through {
                    Through::Purpose(purpose) => ThroughDTO::Purpose(purpose.as_str().to_owned()),
                    Through::Address(email) => ThroughDTO::Address(email.as_str().to_owned()),
                    Through::Account => ThroughDTO::Account,
                },
                joined_at: clock::text::serialize(joined.joined_at),
                shut_out_at: joined.shut_out_at.map(clock::text::serialize),
            })
            .collect(),
    ))
}

/// Shuts a guest out of the subject they joined, for an owner or an author of its project.
pub(crate) async fn shut_out(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Path(guest): Path<String>,
) -> Result<StatusCode, Problem> {
    guests
        .shut_out(&guest, &agent)
        .await
        .map_err(crate::to_problem)?;

    Ok(StatusCode::NO_CONTENT)
}

/// Sends a guest who left an address a new link of their own, for an owner or an author of its project,
/// and answers whether the mail went out.
pub(crate) async fn send_link_again(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Path(guest): Path<String>,
) -> Result<Json<MailedResponse>, Problem> {
    let mailed = guests
        .send_link_again(&guest, &agent)
        .await
        .map_err(crate::to_problem)?;

    Ok(Json(MailedResponse { mailed }))
}

/// Lets a guest shut out back in, for an owner or an author of the subject's project.
pub(crate) async fn let_back_in(
    State(guests): State<GuestsCore>,
    Extension(agent): Extension<Agent>,
    Path(guest): Path<String>,
) -> Result<StatusCode, Problem> {
    guests
        .let_back_in(&guest, &agent)
        .await
        .map_err(crate::to_problem)?;

    Ok(StatusCode::NO_CONTENT)
}
