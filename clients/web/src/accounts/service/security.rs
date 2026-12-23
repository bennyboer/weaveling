use accounts_contract::{
    AddKeyRequest, AddedKeyDTO, KeyChallengeDTO, KeyChallengeRequest, KeyDTO, PasswordRequest,
    PreferredWayRequest, PromoteKeyRequest, RecoveryCodesDTO, RenameKeyRequest, SettingUpTotpDTO,
    TotpCodeRequest, key_role, second_step_way,
};

use crate::accounts::model::{HeldKey, KeyId, PreferredWay, SecondStepWay};
use crate::accounts::service::SUBJECT;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const TOTP: &str = "/api/accounts/current/totp";
const KEYS: &str = "/api/accounts/current/keys";
const PREFERRED_WAY: &str = "/api/accounts/current/second-step/preferred";
const KEY_CHALLENGE: &str = "/api/accounts/current/keys/challenge";
const TOTP_SETUP: &str = "/api/accounts/current/totp/setup";
const RECOVERY_CODES: &str = "/api/accounts/current/recovery-codes";
const TOTP_SETUP_FINISH: &str = "/api/accounts/current/totp/setup/finish";

pub async fn begin_setting_up_totp(password: &str) -> Result<SettingUpTotpDTO, ApiError> {
    let payload = PasswordRequest {
        password: password.to_owned(),
    };

    http::parsed(
        http::sent_with(Request::post(TOTP_SETUP), &payload).await?,
        SUBJECT,
    )
    .await
}

pub async fn finish_setting_up_totp(code: &str) -> Result<Vec<String>, ApiError> {
    let payload = TotpCodeRequest {
        code: code.to_owned(),
    };
    let shown: RecoveryCodesDTO = http::parsed(
        http::sent_with(Request::post(TOTP_SETUP_FINISH), &payload).await?,
        SUBJECT,
    )
    .await?;

    Ok(shown.codes)
}

pub async fn choose_preferred_way(way: PreferredWay) -> Result<(), ApiError> {
    let payload = PreferredWayRequest {
        preferred_way: match way {
            PreferredWay::Chosen(SecondStepWay::Totp) => second_step_way::TOTP,
            PreferredWay::Chosen(SecondStepWay::Key) => second_step_way::KEY,
            PreferredWay::LastUsed => second_step_way::LAST_USED,
        }
        .to_owned(),
    };

    http::checked(
        http::sent_with(Request::put(PREFERRED_WAY), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

pub async fn turn_off_totp(password: &str) -> Result<(), ApiError> {
    let payload = PasswordRequest {
        password: password.to_owned(),
    };

    http::checked(
        http::sent_with(Request::delete(TOTP), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

pub async fn draw_recovery_codes(password: &str) -> Result<Vec<String>, ApiError> {
    let payload = PasswordRequest {
        password: password.to_owned(),
    };
    let drawn: RecoveryCodesDTO = http::parsed(
        http::sent_with(Request::post(RECOVERY_CODES), &payload).await?,
        SUBJECT,
    )
    .await?;

    Ok(drawn.codes)
}

/// Returns the account's keys that answer its second step, the oldest first.
pub async fn keys() -> Result<Vec<HeldKey>, ApiError> {
    let listed: Vec<KeyDTO> = http::got(KEYS, SUBJECT).await?;

    listed.into_iter().map(to_held_key).collect()
}

pub(super) fn to_held_key(key: KeyDTO) -> Result<HeldKey, ApiError> {
    Ok(HeldKey {
        since: crate::accounts::model::moment(&key.since)?,
        signs_in_alone: key.role == key_role::PRIMARY,
        id: KeyId::from(key.key),
        name: key.name,
    })
}

/// Starts adding a passkey or a security key.
/// Returns the options the browser needs to make the key.
/// If `replacing` names a key, the new key takes its place.
pub async fn begin_adding_key(
    passkey: bool,
    replacing: Option<&KeyId>,
    password: &str,
) -> Result<serde_json::Value, ApiError> {
    let payload = KeyChallengeRequest {
        role: if passkey {
            key_role::PRIMARY
        } else {
            key_role::SECOND_FACTOR
        }
        .to_owned(),
        replacing: replacing.map(|key| key.as_str().to_owned()),
        password: password.to_owned(),
    };
    let asked: KeyChallengeDTO = http::parsed(
        http::sent_with(Request::post(KEY_CHALLENGE), &payload).await?,
        SUBJECT,
    )
    .await?;

    Ok(asked.options)
}

pub async fn promote_key(
    id: &KeyId,
    answer: serde_json::Value,
    password: &str,
) -> Result<(), ApiError> {
    let payload = PromoteKeyRequest {
        answer,
        password: password.to_owned(),
    };

    http::checked(
        http::sent_with(Request::post(&format!("{KEYS}/{id}/promote")), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

/// Turns a passkey into a key that answers the second step.
/// Returns the new recovery codes if this is the account's first second step.
pub async fn demote_key(id: &KeyId, password: &str) -> Result<Option<Vec<String>>, ApiError> {
    let payload = PasswordRequest {
        password: password.to_owned(),
    };
    let demoted: AddedKeyDTO = http::parsed(
        http::sent_with(Request::post(&format!("{KEYS}/{id}/demote")), &payload).await?,
        SUBJECT,
    )
    .await?;

    Ok(demoted.recovery_codes)
}

/// Adds the key the browser made, under the given name.
/// Returns the new recovery codes if this is the account's first second step.
pub async fn finish_adding_key(
    name: &str,
    answer: serde_json::Value,
) -> Result<Option<Vec<String>>, ApiError> {
    let payload = AddKeyRequest {
        name: name.to_owned(),
        answer,
    };
    let added: AddedKeyDTO = http::parsed(
        http::sent_with(Request::post(KEYS), &payload).await?,
        SUBJECT,
    )
    .await?;

    Ok(added.recovery_codes)
}

pub async fn rename_key(id: &KeyId, name: &str) -> Result<(), ApiError> {
    let payload = RenameKeyRequest {
        name: name.to_owned(),
    };

    http::checked(
        http::sent_with(Request::patch(&format!("{KEYS}/{id}")), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

pub async fn remove_key(id: &KeyId, password: &str) -> Result<(), ApiError> {
    let payload = PasswordRequest {
        password: password.to_owned(),
    };

    http::checked(
        http::sent_with(Request::delete(&format!("{KEYS}/{id}")), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}
