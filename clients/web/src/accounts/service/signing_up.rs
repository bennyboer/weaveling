use accounts_contract::{
    BecomeOperatorRequest, NewPasswordRequest, PasswordResetRequest, SendCodeRequest,
    SignUpByInvitationRequest, SignUpRequest, VerifyEmailRequest,
};

use crate::accounts::SignedInAccount;
use crate::accounts::service::{ACCOUNTS, SUBJECT};
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const BY_INVITATION: &str = "/api/accounts/by-invitation";
const VERIFICATION: &str = "/api/accounts/verification";
const NEW_CODE: &str = "/api/accounts/verification/code";
const PASSWORD_RESET: &str = "/api/accounts/password-reset";
const NEW_PASSWORD: &str = "/api/accounts/password";
const OPERATORS: &str = "/api/operators";

pub async fn sign_up_by_invitation(
    token: &str,
    name: &str,
    password: &str,
) -> Result<SignedInAccount, ApiError> {
    let payload = SignUpByInvitationRequest {
        token: token.to_owned(),
        name: name.to_owned(),
        password: password.to_owned(),
    };
    let response = http::sent_with(Request::post(BY_INVITATION), &payload).await?;

    crate::accounts::service::sessions::to_signed_in_account(http::parsed(response, SUBJECT).await?)
}

pub async fn sign_up(
    email: &str,
    name: &str,
    password: &str,
    operator_code: Option<&str>,
) -> Result<(), ApiError> {
    let payload = SignUpRequest {
        email: email.to_owned(),
        name: name.to_owned(),
        password: password.to_owned(),
        operator_code: operator_code.map(str::to_owned),
        language: Some(spoken()),
    };

    http::checked(
        http::sent_with(Request::post(ACCOUNTS), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

pub async fn verify(email: &str, code: &str) -> Result<(), ApiError> {
    let payload = VerifyEmailRequest {
        email: email.to_owned(),
        code: code.to_owned(),
    };

    http::checked(
        http::sent_with(Request::post(VERIFICATION), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

pub async fn send_code_again(email: &str) -> Result<(), ApiError> {
    let payload = SendCodeRequest {
        email: email.to_owned(),
        language: Some(spoken()),
    };

    http::checked(
        http::sent_with(Request::post(NEW_CODE), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

pub async fn ask_to_reset_password(email: &str) -> Result<(), ApiError> {
    let payload = PasswordResetRequest {
        email: email.to_owned(),
        language: Some(spoken()),
    };

    http::checked(
        http::sent_with(Request::post(PASSWORD_RESET), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

pub async fn reset_password(email: &str, code: &str, password: &str) -> Result<(), ApiError> {
    let payload = NewPasswordRequest {
        email: email.to_owned(),
        code: code.to_owned(),
        password: password.to_owned(),
    };

    http::checked(
        http::sent_with(Request::post(NEW_PASSWORD), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

pub async fn become_operator(code: &str) -> Result<(), ApiError> {
    let payload = BecomeOperatorRequest {
        code: code.to_owned(),
    };

    http::checked(
        http::sent_with(Request::post(OPERATORS), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

/// The tag of the language the page speaks, for a mail asked for from it.
fn spoken() -> String {
    crate::speech::spoken_here().tag().to_owned()
}
