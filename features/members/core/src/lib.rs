mod authorizer;
mod catalog;
mod error;
mod members;
mod members_core;
mod service;

#[cfg(test)]
mod members_tests;

pub use accounts_support::{
    AccountPeople, AccountsError, InMemoryAccountPeople, KnownAccounts, Person,
};
pub use authorizer::MembersAuthorizer;
pub use catalog::{CatalogError, Leaving, Membership, MembershipCatalog, Pictured, ProjectMembers};
pub use error::MembersCoreError;
pub use members::{
    KIND, Member, Members, MembersCommand, MembersError, MembersEvent, ProjectLink, Role,
};
pub use members_core::{AccountParts, ListedMember, MembersCore, MembersStores};
pub use projects_support::{InMemoryKnownProjects, KnownProjects, ProjectTrash, ProjectsError};
pub use tombstones::{InMemoryTombstones, Tombstones};
