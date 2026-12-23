use accounts_contract::{
    KeyAnswerRequest, KeyChallengeDTO, PasskeyChallengeDTO, PasskeySignInRequest, ServiceModeDTO,
    SignInRequest, SignedInDTO, TotpCodeRequest, deletion_asked_by, second_step_way, stage,
};

use crate::accounts::model::AccountId;
use crate::accounts::service::SUBJECT;
use crate::accounts::{
    PendingDeletion, PreferredWay, SecondFactorInUse, SecondStepWay, SignInState, SignedInAccount,
};
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;
use crate::speech::language::Language;

const MODE: &str = "/api/service/mode";
const SESSIONS: &str = "/api/sessions";
const CURRENT: &str = "/api/sessions/current";
const ANSWERED_BY_KEY: &str = "/api/sessions/current/key";
const KEY_ASKED: &str = "/api/sessions/current/key/challenge";
const PASSKEY_ASKED: &str = "/api/sessions/passkey/challenge";
const SIGNED_IN_BY_PASSKEY: &str = "/api/sessions/passkey";
const ANSWERED_BY_TOTP: &str = "/api/sessions/current/totp";
const ANSWERED_BY_RECOVERY_CODE: &str = "/api/sessions/current/recovery-code";

pub async fn current() -> Result<(SignInState, ServiceModeDTO), ApiError> {
    let mode: ServiceModeDTO = http::got(MODE, SUBJECT).await?;
    if mode.accounts.is_none() {
        return Ok((SignInState::NoAccounts, mode));
    }

    let response = http::sent(Request::get(CURRENT)).await?;
    let state = match response.status() {
        401 => SignInState::SignedOut,
        _ => {
            let account = to_signed_in_account(http::parsed(response, SUBJECT).await?)?;
            if account.owes_second_factor {
                SignInState::OwingSecondFactor(account)
            } else if account.deletion.is_some() {
                SignInState::DeletionPending(account)
            } else {
                SignInState::SignedIn(account)
            }
        }
    };

    Ok((state, mode))
}

pub async fn sign_in(email: &str, password: &str) -> Result<SignedInAccount, ApiError> {
    let payload = SignInRequest {
        email: email.to_owned(),
        password: password.to_owned(),
    };
    let response = http::sent_with(Request::post(SESSIONS), &payload).await?;

    to_signed_in_account(http::parsed(response, SUBJECT).await?)
}

pub async fn answer_with_totp(code: &str) -> Result<SignedInAccount, ApiError> {
    second_factor_answered(ANSWERED_BY_TOTP, code).await
}

fn to_second_step_way(told: &str) -> Result<SecondStepWay, ApiError> {
    match told {
        second_step_way::TOTP => Ok(SecondStepWay::Totp),
        second_step_way::KEY => Ok(SecondStepWay::Key),
        _ => Err(ApiError::Unexpected),
    }
}

pub async fn begin_answering_with_key() -> Result<serde_json::Value, ApiError> {
    let asked: KeyChallengeDTO =
        http::parsed(http::sent(Request::post(KEY_ASKED)).await?, SUBJECT).await?;

    Ok(asked.options)
}

pub async fn answer_with_key(answer: serde_json::Value) -> Result<SignedInAccount, ApiError> {
    let response =
        http::sent_with(Request::post(ANSWERED_BY_KEY), &KeyAnswerRequest { answer }).await?;

    to_signed_in_account(http::parsed(response, SUBJECT).await?)
}

/// Starts signing in with a passkey.
/// Returns the id of this sign-in and the options the browser needs to show the passkeys of this site.
pub async fn begin_signing_in_with_passkey() -> Result<(String, serde_json::Value), ApiError> {
    let asked: PasskeyChallengeDTO =
        http::parsed(http::sent(Request::post(PASSKEY_ASKED)).await?, SUBJECT).await?;

    Ok((asked.signing_in, asked.options))
}

pub async fn sign_in_with_passkey(
    signing_in: String,
    answer: serde_json::Value,
) -> Result<SignedInAccount, ApiError> {
    let payload = PasskeySignInRequest { signing_in, answer };
    let response = http::sent_with(Request::post(SIGNED_IN_BY_PASSKEY), &payload).await?;

    to_signed_in_account(http::parsed(response, SUBJECT).await?)
}

pub async fn answer_with_recovery_code(code: &str) -> Result<SignedInAccount, ApiError> {
    second_factor_answered(ANSWERED_BY_RECOVERY_CODE, code).await
}

async fn second_factor_answered(at: &str, code: &str) -> Result<SignedInAccount, ApiError> {
    let payload = TotpCodeRequest {
        code: code.to_owned(),
    };
    let response = http::sent_with(Request::post(at), &payload).await?;

    to_signed_in_account(http::parsed(response, SUBJECT).await?)
}

pub async fn sign_out() -> Result<(), ApiError> {
    http::checked(http::sent(Request::delete(CURRENT)).await?, SUBJECT)
        .await
        .map(|_| ())
}

pub(super) fn to_signed_in_account(signed_in: SignedInDTO) -> Result<SignedInAccount, ApiError> {
    let second_factor = signed_in
        .second_factor
        .map(|factor| {
            Ok::<_, ApiError>(SecondFactorInUse {
                since: crate::accounts::model::moment(&factor.since)?,
                recovery_codes_left: factor.recovery_codes_left,
                answered_by_totp: factor.answered_by_totp,
                answered_by_key: factor.answered_by_key,
                preferred_way: match factor.preferred_way.as_str() {
                    second_step_way::LAST_USED => PreferredWay::LastUsed,
                    chosen => PreferredWay::Chosen(to_second_step_way(chosen)?),
                },
                asked_way: to_second_step_way(&factor.asked_way)?,
            })
        })
        .transpose()?;

    Ok(SignedInAccount {
        account: AccountId::from(signed_in.account),
        name: signed_in.name,
        email: signed_in.email,
        operator: signed_in.operator,
        second_factor,
        owes_second_factor: signed_in.stage == stage::SECOND_FACTOR_OWED,
        picture: signed_in.picture,
        language: signed_in.language.as_deref().and_then(Language::from_tag),
        deletion: match (signed_in.stage.as_str(), signed_in.deletion) {
            (stage::DELETION_PENDING, Some(deletion)) => Some(PendingDeletion {
                until: crate::accounts::model::moment(&deletion.until)?,
                by_the_operator: deletion.by == deletion_asked_by::OPERATOR,
            }),
            _ => None,
        },
    })
}
