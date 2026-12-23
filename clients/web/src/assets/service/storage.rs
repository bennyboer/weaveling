use assets_contract::{
    AccountLimitRequest, AccountStorageDTO, AccountsStorageDTO, InstanceStorageDTO,
    ProjectOwnerDTO, ProjectStorageDTO, ProjectsStorageDTO, sort,
};

use crate::accounts::model::AccountId;
use crate::assets::model::{
    AccountStorage, AccountsPage, ProjectOwner, ProjectStorage, ProjectsPage, Usage,
};
use crate::assets::service::address;
use crate::assets::service::address::{ASSET, ASSETS};
use crate::projects::model::ProjectId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const INSTANCE: &str = "/api/assets/storage";
const ACCOUNTS: &str = "/api/assets/storage/accounts";
const PROJECTS: &str = "/api/assets/storage/projects";

fn accounts_listing(search: &str, after: Option<&str>) -> String {
    storage_listing(ACCOUNTS, search, after)
}

fn projects_listing(search: &str, after: Option<&str>) -> String {
    storage_listing(PROJECTS, search, after)
}

fn storage_listing(listing: &str, search: &str, after: Option<&str>) -> String {
    address::addressed(
        listing,
        &[
            ("sort", Some(sort::MOST_USED.to_owned())),
            ("after", after.map(str::to_owned)),
            (
                "search",
                Some(search.trim().to_owned()).filter(|term| !term.is_empty()),
            ),
        ],
    )
}

fn limit_of(account: &AccountId) -> String {
    format!("{ASSETS}/accounts/{account}/limit")
}

/// Returns how much storage the whole instance uses, and its limit. For an operator only.
pub async fn instance() -> Result<Usage, ApiError> {
    let told: InstanceStorageDTO = http::got(INSTANCE, ASSET).await?;

    Ok(Usage {
        used: told.used,
        most: told.most,
    })
}

/// Lists the accounts that use storage, the ones using the most first. For an operator only.
/// With a search term, only accounts whose name or email contains it are listed.
pub async fn accounts(search: &str, after: Option<&str>) -> Result<AccountsPage, ApiError> {
    let page: AccountsStorageDTO = http::got(&accounts_listing(search, after), ASSET).await?;

    Ok(AccountsPage {
        items: page
            .accounts
            .into_iter()
            .map(crate::assets::service::storage::to_account_storage)
            .collect(),
        next: page.next,
    })
}

fn to_account_storage(told: AccountStorageDTO) -> AccountStorage {
    AccountStorage {
        account: AccountId::from(told.account),
        name: told.name,
        email: told.email,
        used: told.used,
        most: told.most,
        own_limit: told.own_limit,
    }
}

/// Lists the projects that use storage, the ones using the most first, with their owners. For an operator only.
/// With a search term, only projects whose name contains it are listed.
pub async fn projects(search: &str, after: Option<&str>) -> Result<ProjectsPage, ApiError> {
    let page: ProjectsStorageDTO = http::got(&projects_listing(search, after), ASSET).await?;

    Ok(ProjectsPage {
        items: page
            .projects
            .into_iter()
            .map(crate::assets::service::storage::to_project_storage)
            .collect(),
        next: page.next,
    })
}

fn to_project_storage(told: ProjectStorageDTO) -> ProjectStorage {
    ProjectStorage {
        project: ProjectId::from(told.project),
        name: told.name,
        used: told.used,
        most: told.most,
        owners: told
            .owners
            .into_iter()
            .map(crate::assets::service::storage::to_project_owner)
            .collect(),
    }
}

fn to_project_owner(told: ProjectOwnerDTO) -> ProjectOwner {
    ProjectOwner {
        account: AccountId::from(told.account),
        name: told.name,
        email: told.email,
    }
}

/// Gives an account its own storage limit. For an operator only.
pub async fn give_limit(account: &AccountId, most: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent_with(
            Request::put(&limit_of(account)),
            &AccountLimitRequest { most },
        )
        .await?,
        ASSET,
    )
    .await
    .map(|_| ())
}

/// Removes an account's own storage limit, so the default limit applies again. For an operator only.
pub async fn take_back_limit(account: &AccountId) -> Result<(), ApiError> {
    http::checked(
        http::sent(Request::delete(&limit_of(account))).await?,
        ASSET,
    )
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn the_accounts_are_asked_for_the_most_used_first_and_by_their_search() {
        // expect: no search term asks for every account
        assert_eq!(
            accounts_listing("  ", None),
            "/api/assets/storage/accounts?sort=most-used"
        );
        // and: a page goes on from its cursor
        assert_eq!(
            accounts_listing("", Some("2048.account_ada")),
            "/api/assets/storage/accounts?sort=most-used&after=2048.account_ada"
        );
        // and: a term is trimmed and sent as part of the address
        assert_eq!(
            accounts_listing(" ada lovelace ", None),
            "/api/assets/storage/accounts?sort=most-used&search=ada%20lovelace"
        );
        // and: signs that mean something in an address are encoded
        assert_eq!(
            accounts_listing("ada+1@example.com&x", None),
            "/api/assets/storage/accounts?sort=most-used&search=ada%2B1%40example.com%26x"
        );
        // and: letters beyond ascii are encoded byte by byte
        assert_eq!(
            accounts_listing("jürgen", None),
            "/api/assets/storage/accounts?sort=most-used&search=j%C3%BCrgen"
        );
    }

    #[test]
    fn the_projects_are_asked_for_like_the_accounts() {
        // expect: the projects' own address, with the same order, cursor and search
        assert_eq!(
            projects_listing("loom", Some("2048.project_1")),
            "/api/assets/storage/projects?sort=most-used&after=2048.project_1&search=loom"
        );
    }
}
