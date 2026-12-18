use assets_contract::{
    AccountLimitRequest, AccountsStorageDTO, InstanceStorageDTO, ProjectsStorageDTO, sort,
};
use gloo_net::http::Request;

use crate::assets::service::Usage;
use crate::assets::service::address;
use crate::assets::service::address::{ASSET, ASSETS};
use crate::http;
use crate::http::ApiError;
use crate::paged::Page;

const INSTANCE: &str = "/api/assets/storage";
const ACCOUNTS: &str = "/api/assets/storage/accounts";
const PROJECTS: &str = "/api/assets/storage/projects";

/// How much storage one account uses, as an operator sees it.
/// `name` and `email` are missing if the assets feature never heard them.
/// `most` is the account's own limit if `own_limit`, or else the default limit for accounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountStorage {
    pub account: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub used: u64,
    pub most: Option<u64>,
    pub own_limit: bool,
}

/// One page of accounts, the ones using the most first.
pub type AccountsPage = Page<AccountStorage>;

/// An owner of a project, with name and email if the assets feature heard them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectOwner {
    pub account: String,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// How much storage one project uses, its limit, and its owners, as an operator sees it.
/// `name` is missing if the assets feature never heard it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectStorage {
    pub project: String,
    pub name: Option<String>,
    pub used: u64,
    pub most: Option<u64>,
    pub owners: Vec<ProjectOwner>,
}

/// One page of projects, the ones using the most first.
pub type ProjectsPage = Page<ProjectStorage>;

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

fn limit_of(account: &str) -> String {
    format!("{ASSETS}/accounts/{account}/limit")
}

/// Returns how much storage the whole instance uses, and its limit. For an operator only.
pub async fn instance() -> Result<Usage, ApiError> {
    let told: InstanceStorageDTO =
        http::parsed(http::sent(Request::get(INSTANCE)).await?, ASSET).await?;

    Ok(Usage {
        used: told.used,
        most: told.most,
    })
}

/// Lists the accounts that use storage, the ones using the most first. For an operator only.
/// With a search term, only accounts whose name or email contains it are listed.
pub async fn accounts(search: &str, after: Option<&str>) -> Result<AccountsPage, ApiError> {
    let page: AccountsStorageDTO = http::parsed(
        http::sent(Request::get(&accounts_listing(search, after))).await?,
        ASSET,
    )
    .await?;

    Ok(AccountsPage {
        items: page
            .accounts
            .into_iter()
            .map(|told| AccountStorage {
                account: told.account,
                name: told.name,
                email: told.email,
                used: told.used,
                most: told.most,
                own_limit: told.own_limit,
            })
            .collect(),
        next: page.next,
    })
}

/// Lists the projects that use storage, the ones using the most first, with their owners. For an operator only.
/// With a search term, only projects whose name contains it are listed.
pub async fn projects(search: &str, after: Option<&str>) -> Result<ProjectsPage, ApiError> {
    let page: ProjectsStorageDTO = http::parsed(
        http::sent(Request::get(&projects_listing(search, after))).await?,
        ASSET,
    )
    .await?;

    Ok(ProjectsPage {
        items: page
            .projects
            .into_iter()
            .map(|told| ProjectStorage {
                project: told.project,
                name: told.name,
                used: told.used,
                most: told.most,
                owners: told
                    .owners
                    .into_iter()
                    .map(|owner| ProjectOwner {
                        account: owner.account,
                        name: owner.name,
                        email: owner.email,
                    })
                    .collect(),
            })
            .collect(),
        next: page.next,
    })
}

/// Gives an account its own storage limit. For an operator only.
pub async fn give_limit(account: &str, most: u64) -> Result<(), ApiError> {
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
pub async fn take_back_limit(account: &str) -> Result<(), ApiError> {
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
