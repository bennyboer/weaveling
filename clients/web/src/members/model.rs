use members_contract::{MemberDTO, role};

use crate::accounts::model::AccountId;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::working_copy::Versioned;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Author,
    Reader,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub account: AccountId,
    pub role: Role,
    pub name: Option<String>,
    pub email: Option<String>,
    pub picture: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Members {
    pub version: u64,
    pub people: Vec<Member>,
}

/// Someone as others who know them see them: the name they signed up with, and the picture they show if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub account: AccountId,
    pub name: String,
    pub picture: Option<String>,
}

impl Versioned for Members {
    fn version(&self) -> u64 {
        self.version
    }
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Owner, Role::Author, Role::Reader];

    pub fn named(self) -> &'static str {
        match self {
            Self::Owner => role::OWNER,
            Self::Author => role::AUTHOR,
            Self::Reader => role::READER,
        }
    }

    pub fn of(named: &str) -> Option<Role> {
        to_role(named).ok()
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Owner => "members-role-owner",
            Self::Author => "members-role-author",
            Self::Reader => "members-role-reader",
        }
    }
}

fn to_role(told: &str) -> Result<Role, ApiError> {
    match told {
        role::OWNER => Ok(Role::Owner),
        role::AUTHOR => Ok(Role::Author),
        role::READER => Ok(Role::Reader),
        _ => Err(ApiError::Unexpected),
    }
}

pub fn to_member(member: MemberDTO) -> Result<Member, ApiError> {
    Ok(Member {
        role: to_role(&member.role)?,
        account: AccountId::from(member.account),
        name: member.name,
        email: member.email,
        picture: member.picture,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_member_as(role: &str) -> MemberDTO {
        MemberDTO {
            account: "account_1".to_owned(),
            role: role.to_owned(),
            name: Some("Ada Lovelace".to_owned()),
            email: Some("ada@example.com".to_owned()),
            leaving_until: None,
            picture: Some("asset_ada".to_owned()),
        }
    }

    #[test]
    fn each_role_told_is_read_as_that_role_with_whatever_else_was_told() {
        // expect: a member told as each role is listed as it, the rest as told
        for (named, read) in [
            (role::OWNER, Role::Owner),
            (role::AUTHOR, Role::Author),
            (role::READER, Role::Reader),
        ] {
            assert_eq!(
                to_member(a_member_as(named)),
                Ok(Member {
                    account: AccountId::from("account_1".to_owned()),
                    role: read,
                    name: Some("Ada Lovelace".to_owned()),
                    email: Some("ada@example.com".to_owned()),
                    picture: Some("asset_ada".to_owned()),
                })
            );
        }
    }

    #[test]
    fn every_role_goes_by_the_name_the_contract_gives_it() {
        // expect: every role is read back from its name
        for chosen in Role::ALL {
            assert_eq!(Role::of(chosen.named()), Some(chosen));
        }
        // and: the names are the contract's
        assert_eq!(
            Role::ALL.map(Role::named),
            [role::OWNER, role::AUTHOR, role::READER]
        );
        // and: no other name is a role
        assert_eq!(Role::of("editor"), None);
    }

    #[test]
    fn a_role_nobody_declared_is_not_guessed_at() {
        // expect: a member told as an undeclared role is unexpected
        assert_eq!(to_member(a_member_as("editor")), Err(ApiError::Unexpected));
    }
}
