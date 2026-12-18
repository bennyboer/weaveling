use accounts_contract::{AccountPageDTO, LockRequest, WaysInDTO};
use gloo_net::http::Request;

use crate::accounts::WaysIn;
use crate::accounts::listed::{AccountPage, ListedAccount, moment};
use crate::accounts::service::{ACCOUNT, security};
use crate::http;
use crate::http::ApiError;

const INSTANCE_ACCOUNTS: &str = "/api/accounts";

pub async fn list_accounts(after: Option<&str>) -> Result<AccountPage, ApiError> {
    let asked = match after {
        Some(after) => format!("{INSTANCE_ACCOUNTS}?after={after}"),
        None => INSTANCE_ACCOUNTS.to_owned(),
    };
    let page: AccountPageDTO =
        http::parsed(http::sent(Request::get(&asked)).await?, ACCOUNT).await?;

    AccountPage::of(page)
}

pub async fn listed_account(id: &str) -> Result<ListedAccount, ApiError> {
    let mut after = None;
    loop {
        let page = list_accounts(after.as_deref()).await?;
        if let Some(found) = page.items.into_iter().find(|account| account.id == id) {
            return Ok(found);
        }
        after = Some(page.next.ok_or(ApiError::NotFound(ACCOUNT))?);
    }
}

pub async fn lock_account(id: &str, reason: &str, on: u64) -> Result<(), ApiError> {
    let payload = LockRequest {
        reason: reason.to_owned(),
    };

    http::checked(
        http::sent_with(http::made_on(Request::put(&locked(id)), on), &payload).await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

pub async fn unlock_account(id: &str, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(Request::delete(&locked(id)), on)).await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

pub async fn appoint_operator(id: &str, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(Request::put(&role(id)), on)).await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

pub async fn dismiss_operator(id: &str, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(Request::delete(&role(id)), on)).await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

fn role(id: &str) -> String {
    format!("{INSTANCE_ACCOUNTS}/{id}/operator")
}

fn deleted(id: &str) -> String {
    format!("{INSTANCE_ACCOUNTS}/{id}/deletion")
}

pub async fn mark_for_deletion(id: &str, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(Request::put(&deleted(id)), on)).await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

pub async fn keep_account_of(id: &str, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(Request::delete(&deleted(id)), on)).await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

fn locked(id: &str) -> String {
    format!("{INSTANCE_ACCOUNTS}/{id}/lock")
}

pub async fn remove_totp(id: &str, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(
            Request::delete(&format!("{INSTANCE_ACCOUNTS}/{id}/totp")),
            on,
        ))
        .await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

/// Returns the ways an account can sign in, as the operator sees them.
pub async fn ways_in(id: &str) -> Result<WaysIn, ApiError> {
    let told: WaysInDTO = http::parsed(
        http::sent(Request::get(&format!("{INSTANCE_ACCOUNTS}/{id}/ways-in"))).await?,
        ACCOUNT,
    )
    .await?;

    Ok(WaysIn {
        keys: told
            .keys
            .into_iter()
            .map(security::held_key)
            .collect::<Result<_, _>>()?,
        totp_since: told.totp_since.as_deref().map(moment).transpose()?,
        recovery_codes_left: told.recovery_codes_left,
    })
}

pub async fn remove_key_of(id: &str, key: &str, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(
            Request::delete(&format!("{INSTANCE_ACCOUNTS}/{id}/keys/{key}")),
            on,
        ))
        .await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}
