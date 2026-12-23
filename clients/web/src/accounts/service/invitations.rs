use accounts_contract::{
    DeclineInvitationRequest, DeclinedInvitationDTO, TakeUpInvitationRequest, refused,
};

use crate::accounts::service::ACCOUNT;
use crate::invitations::model::InvitationId;
use crate::shared::networking::asking;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const TAKEN_UP: &str = "/api/accounts/current/invitations/accept";
const MY_INVITATIONS: &str = "/api/accounts/current/invitations";
const TURNED_DOWN: &str = "/api/accounts/current/invitations/decline";

pub async fn take_up_invitation(token: &str) -> Result<(), ApiError> {
    let payload = TakeUpInvitationRequest {
        token: token.to_owned(),
    };

    http::checked(
        http::sent_with(Request::post(TAKEN_UP), &payload).await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

/// Turns down the invitation the token is for, telling the project it was into, if any.
pub async fn decline_invitation(token: &str) -> Result<Option<String>, ApiError> {
    let payload = DeclineInvitationRequest {
        token: token.to_owned(),
    };
    let declined: DeclinedInvitationDTO = http::parsed(
        http::sent_with(Request::post(TURNED_DOWN), &payload).await?,
        ACCOUNT,
    )
    .await?;

    Ok(declined.project)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Accept,
    Decline,
}

fn answered_at(invitation: &InvitationId, answer: Answer) -> String {
    let answered = match answer {
        Answer::Accept => "accept",
        Answer::Decline => "decline",
    };

    format!("{MY_INVITATIONS}/{invitation}/{answered}")
}

/// Answers an invitation sent to the account.
///
/// If the server refuses the invitation as invalid, the answer is sent again a few times.
/// This is because the list of invitations can show an invitation a moment before it can be accepted.
pub async fn answer_invitation(invitation: &InvitationId, answer: Answer) -> Result<(), ApiError> {
    asking::until_it_holds(
        || invitation_answered(invitation, answer),
        |answered| !not_yet_takeable(answered),
        asking::paused,
    )
    .await
}

async fn invitation_answered(invitation: &InvitationId, answer: Answer) -> Result<(), ApiError> {
    http::checked(
        http::sent(Request::post(&answered_at(invitation, answer))).await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

fn not_yet_takeable(answered: &Result<(), ApiError>) -> bool {
    matches!(answered, Err(ApiError::Rejected(refusal)) if refusal.kind.as_deref() == Some(refused::INVITATION_INVALID))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invitation_is_accepted_or_declined_at_its_own_address() {
        // expect: each answer goes to the invitation's address under its own name
        assert_eq!(
            answered_at(
                &InvitationId::from("invitation_1".to_owned()),
                Answer::Accept
            ),
            "/api/accounts/current/invitations/invitation_1/accept"
        );
        assert_eq!(
            answered_at(
                &InvitationId::from("invitation_1".to_owned()),
                Answer::Decline
            ),
            "/api/accounts/current/invitations/invitation_1/decline"
        );
    }
}
