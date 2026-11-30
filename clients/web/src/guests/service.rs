use gloo_net::http::Request;
use guests_contract::{GuestInvitationDTO, MakeGuestInvitationRequest, SubjectDTO};

use crate::guests::model::GuestInvitation;
use crate::http;
use crate::http::ApiError;
use crate::readings::reading_copies::ReadingCopyId;

const INVITATIONS: &str = "/api/guests/invitations";
const INVITATION: &str = "invitation";

/// The invitations to a copy, the newest first, those withdrawn after all that still work.
pub async fn invitations_to(copy: &ReadingCopyId) -> Result<Vec<GuestInvitation>, ApiError> {
    let on = SubjectDTO::ReadingCopy(copy.to_string());
    let response = http::sent(Request::get(&format!("{INVITATIONS}?subject={on}"))).await?;
    let listed: Vec<GuestInvitationDTO> = http::parsed(response, INVITATION).await?;

    listed.into_iter().map(GuestInvitation::try_from).collect()
}

pub async fn issue_invitation(
    copy: &ReadingCopyId,
    purpose: &str,
    at_most: Option<u32>,
    password: Option<String>,
) -> Result<GuestInvitation, ApiError> {
    let payload = MakeGuestInvitationRequest {
        subject: SubjectDTO::ReadingCopy(copy.to_string()),
        purpose: purpose.to_owned(),
        at_most,
        password,
    };
    let response = http::sent_with(Request::post(INVITATIONS), &payload).await?;
    let made: GuestInvitationDTO = http::parsed(response, INVITATION).await?;

    GuestInvitation::try_from(made)
}

/// Withdraws an invitation for good: its link leads nowhere any more, and nobody joins through it.
pub async fn withdraw(invitation: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!(
        "{INVITATIONS}/{invitation}/withdrawn"
    )))
    .await?;

    http::checked(response, INVITATION).await.map(|_| ())
}
