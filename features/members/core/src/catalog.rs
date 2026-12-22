use std::error::Error;

use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::members::{Member, Members, ProjectLink, Role};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectMembers {
    pub project: ProjectLink,
    pub version: Version,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    pub project: ProjectLink,
    pub role: Role,
}

/// An account that asked to be deleted, and until when it is kept.
/// This is as the accounts feature last reported it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leaving {
    pub account: AccountId,
    pub until: OffsetDateTime,
}

/// The picture an account shows, as the accounts feature last reported it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pictured {
    pub account: AccountId,
    pub picture: String,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the list of members could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: in `memberships`, each account's role in each project.
/// Names and addresses of accounts are kept by `accounts-support`.
/// In `leaving_accounts`, until when an account that asked to be deleted is kept.
/// In `pictures`, which picture each account shows.
/// `project_member_lists` and `project_trash` keep no personal data.
/// Kept so that members can be listed with their names, and asked for their roles.
/// Cleaned up: `catalogue-members` drops the memberships of a disbanded project.
/// It also drops those of an account that was let go.
/// `let-go-of-deleted-account` forgets a deleted account's name, address and picture.
/// It marks the account as no longer leaving.
/// `forget-old-member-tombstones` then forgets the settled leaving and picture rows.
/// `members-remember-trashed-projects` marks a deleted project's trash state as gone.
/// `forget-old-member-tombstones` then forgets it.
/// `project_member_lists` keeps each project's last version for good.
// TODO D2: forget a project's member list 90 days after it is disbanded
#[async_trait]
pub trait MembershipCatalog: Send + Sync {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        members: &ProjectMembers,
    ) -> Result<(), CatalogError>;

    /// A caller holding a transaction passes it, so the read sees what it wrote
    /// and needs no second connection.
    async fn role_of(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        account: &AccountId,
    ) -> Result<Option<Role>, CatalogError>;

    async fn memberships_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Vec<Membership>, CatalogError>;

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), CatalogError>;

    /// Remembers that a project was deleted at a version, as of a given time.
    /// The project is then out of the trash, and an older trashing arriving late changes nothing.
    async fn forget_trash(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets the trash state of projects deleted before the given time, at most `at_most` of them.
    /// Once no message about their trash can be retried any more, there is nothing left to guard against.
    async fn forget_trash_gone_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// A caller holding a transaction passes it, so the read sees what it wrote
    /// and needs no second connection.
    async fn is_in_the_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError>;

    /// Stores until when an account is leaving.
    /// `until` is none if the account is kept after all, or is already gone.
    /// `at` is the time this is stored.
    /// The account's version is compared, so an older message that arrives late changes nothing.
    async fn remember_leaving(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        until: Option<OffsetDateTime>,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets the accounts that stopped leaving before the given time, at most `at_most` of them.
    /// Once no message about their leaving can be retried any more, there is nothing left to guard against.
    async fn forget_leaving_settled_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// Returns those of the given accounts that are leaving, by account.
    async fn leaving(&self, accounts: &[AccountId]) -> Result<Vec<Leaving>, CatalogError>;

    /// Stores which picture an account shows.
    /// `picture` is none if the account shows no picture, or is already gone.
    /// The account's version is compared, so an older message that arrives late changes nothing.
    /// Showing none is kept with the time `at`, so it can be forgotten once no older message can come any more.
    async fn remember_picture(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        picture: Option<&str>,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets the accounts that came to show no picture before the given time, at most `at_most` of them.
    /// By then, no message with an older picture can be retried any more, so there is nothing left to guard against.
    async fn forget_pictures_settled_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// Returns those of the given accounts that show a picture, by account.
    async fn pictures(&self, accounts: &[AccountId]) -> Result<Vec<Pictured>, CatalogError>;
}

impl ProjectMembers {
    pub fn of(project: ProjectLink, version: Version, members: &Members) -> Self {
        Self {
            project,
            version,
            members: members.members(),
        }
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{Agent, Aggregate, AggregateContext, AggregateId, EventMetadata};
    use time::OffsetDateTime;

    use super::*;
    use crate::members::{KIND, MembersEvent};

    fn stamped(version: u64) -> EventMetadata {
        EventMetadata {
            aggregate: AggregateId::from("project_1"),
            kind: KIND,
            version: Version::of(version),
            agent: Agent::System,
            occurred_at: OffsetDateTime::UNIX_EPOCH,
            is_snapshot: false,
            context: AggregateContext::default(),
        }
    }

    #[test]
    fn the_members_of_a_project_are_listed_as_of_their_version() {
        // given: a project's members, an owner and a reader who joined
        let ada = AccountId::from("account_ada");
        let grace = AccountId::from("account_grace");
        let mut members =
            Members::from_first(&MembersEvent::Founded { owner: ada.clone() }, &stamped(1))
                .expect("founding gives birth");
        members.apply(
            &MembersEvent::Joined {
                account: grace.clone(),
                role: Role::Reader,
            },
            &stamped(2),
        );

        // expect: they are listed with their roles as of that version
        assert_eq!(
            ProjectMembers::of(ProjectLink::from("project_1"), Version::of(2), &members),
            ProjectMembers {
                project: ProjectLink::from("project_1"),
                version: Version::of(2),
                members: vec![
                    Member {
                        account: ada,
                        role: Role::Owner
                    },
                    Member {
                        account: grace,
                        role: Role::Reader
                    },
                ],
            }
        );
    }
}
