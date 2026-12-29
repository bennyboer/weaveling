mod hearing;
mod kept;
mod listening;
mod memory;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use hearing::{HearsAccess, HearsOperators, KeepsAccess};
pub use kept::AccessAuthorizer;
pub use memory::InMemoryAccess;

/// The contracts the listeners of `access` hear, for the code those listeners lay out.
#[doc(hidden)]
pub mod contracts {
    pub use accounts_contract as accounts;
    pub use members_contract as members;
    pub use projects_contract as projects;
}

#[cfg(feature = "postgres")]
pub use postgres::PostgresAccess;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteAccess;

use std::error::Error;

use async_trait::async_trait;
use authorizing::Act;
use eventsourcing::{AccountId, Version};
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

#[derive(Debug, Error)]
pub enum AccessError {
    #[error("who may do what could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

/// What a member may do in a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Owner,
    Author,
    Reader,
}

impl Role {
    pub fn permits(self, act: Act) -> bool {
        match self {
            Role::Owner => true,
            Role::Author => matches!(act, Act::Read | Act::Write),
            Role::Reader => act == Act::Read,
        }
    }
}

/// Who may do what, as far as a feature has heard.
///
/// It stores each member's role in each project, which projects are disbanded or in the trash, and which accounts run the instance.
/// Each update comes with the version of the thing it is about.
/// The newest version wins, so an update that arrives late or twice changes nothing.
/// Things that have ended stay as tombstones until no late update can arrive any more.
/// Personal data: account ids.
/// `access_roles` keeps each account's role in each project.
/// `access_operators` keeps which accounts run the instance.
/// `access_disbanded` and `access_trash` keep no personal data.
/// Kept so that a feature can check who may do what on its own.
/// Cleaned up: a role becomes a tombstone when its member leaves the project.
/// A member also leaves when their account is deleted.
/// An operator becomes a tombstone when the account stops running the instance.
/// A deleted project is disbanded, which ends all its roles at once.
/// Each feature's tombstones chore calls `forget_tombstones_laid_before`.
/// It is named like `forget-old-idea-tombstones`.
#[async_trait]
pub trait KnownAccess: Send + Sync {
    /// Stores an account's role in a project, as of a version of the project's members.
    /// No role means the account is no longer a member, and `at` records since when.
    /// A leaving is kept as the highest version left at even when it is heard late.
    async fn remember_role(
        &self,
        transaction: &mut Transaction,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
        at: OffsetDateTime,
    ) -> Result<(), AccessError>;

    /// Stores that a project's members were disbanded, because the project was deleted.
    /// Nobody is a member of it any more, whatever late updates about it arrive.
    async fn remember_disbanded(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), AccessError>;

    /// Remembers whether a project is in the trash, as of a version of the project.
    /// A project just started is remembered as out of the trash, so the catalog has heard of it from then on.
    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), AccessError>;

    /// Stores whether an account runs the instance, as of a version of the account.
    /// When it no longer does, `at` records since when.
    async fn remember_operator(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        operator: bool,
        at: OffsetDateTime,
    ) -> Result<(), AccessError>;

    /// Deletes the tombstones of things that ended before `before`.
    /// Call it only once no late update about them can arrive any more.
    /// It deletes at most `at_most` of each kind.
    /// Returns how many were deleted.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccessError>;

    /// The account's role in a project it is a member of, unless the project is disbanded.
    /// Whether the project is in the trash is checked separately.
    /// Each read here is made in the transaction given, if any, so it sees what that transaction wrote.
    async fn role_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Role>, AccessError>;

    /// The version of the project's members an account's membership was last told at,
    /// while it is a member and the project is not disbanded.
    /// Leaving and joining again tell a higher version, so what was done before leaving tells a lower one.
    async fn membership_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError>;

    /// The highest version of the project's members an account was told gone at,
    /// whether it joined again since or not, while its role is kept.
    /// What was done while a member at a lower version was done before that leaving.
    async fn leaving_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError>;

    async fn is_in_the_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError>;

    /// Whether the project was heard of, as started or put in the trash, and is not disbanded since.
    /// Where there are no accounts, this alone says whether the project may be worked on.
    async fn is_heard_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError>;

    /// The projects the account is a member of, neither disbanded nor in the trash.
    async fn projects_of(&self, account: &AccountId) -> Result<Vec<String>, AccessError>;

    /// The projects in the trash that the account owns, unless they are disbanded.
    async fn trash_owned_by(&self, account: &AccountId) -> Result<Vec<String>, AccessError>;

    /// Whether two accounts are both members of at least one project that is neither disbanded nor in the trash.
    async fn share_a_project(
        &self,
        one: &AccountId,
        other: &AccountId,
    ) -> Result<bool, AccessError>;

    async fn operates(&self, account: &AccountId) -> Result<bool, AccessError>;

    /// The account ids of a project's owners, unless the project is disbanded.
    async fn owners_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError>;

    /// The account ids of a project's members, whatever their role, unless the project is disbanded.
    async fn members_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_may_do_everything_an_author_read_and_write_and_a_reader_read() {
        // expect: each role permits its acts and no other
        for act in [Act::Read, Act::Write, Act::Manage, Act::Restore] {
            assert!(Role::Owner.permits(act), "{act:?}");
            assert_eq!(
                Role::Author.permits(act),
                matches!(act, Act::Read | Act::Write),
                "{act:?}"
            );
            assert_eq!(Role::Reader.permits(act), act == Act::Read, "{act:?}");
        }
    }
}
