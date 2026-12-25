use eventsourcing::{AccountId, Version};
use members_core::{Member, ProjectLink, ProjectMembers, Role};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryMembershipCatalog, Kept, LeavingAccounts, Pictures};

#[derive(Serialize, Deserialize)]
struct Written {
    projects: Vec<WrittenProject>,
    leaving: Vec<WrittenLeaving>,
    pictures: Vec<WrittenPicture>,
}

#[derive(Serialize, Deserialize)]
struct WrittenProject {
    project: String,
    version: u64,
    members: Vec<WrittenMember>,
}

#[derive(Serialize, Deserialize)]
struct WrittenMember {
    account: String,
    role: WrittenRole,
}

#[derive(Serialize, Deserialize)]
enum WrittenRole {
    Owner,
    Author,
    Reader,
}

#[derive(Serialize, Deserialize)]
struct WrittenLeaving {
    account: String,
    version: u64,
    #[serde(with = "time::serde::rfc3339::option")]
    until: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    settled_at: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize)]
struct WrittenPicture {
    account: String,
    version: u64,
    picture: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    settled_at: Option<OffsetDateTime>,
}

/// The members of every project with their roles, the accounts leaving and until when,
/// and each account's picture, each with the version it was heard at.
impl Snapshotted for InMemoryMembershipCatalog {
    fn held(&self) -> Value {
        let projects = self
            .read()
            .values()
            .map(|members| WrittenProject {
                project: members.project.to_string(),
                version: members.version.count(),
                members: members
                    .members
                    .iter()
                    .map(|member| WrittenMember {
                        account: member.account.to_string(),
                        role: WrittenRole::from(member.role),
                    })
                    .collect(),
            })
            .collect();
        let leaving = self
            .leaving
            .read()
            .expect("membership catalog lock poisoned")
            .iter()
            .map(|(account, (version, until, settled_at))| WrittenLeaving {
                account: account.clone(),
                version: version.count(),
                until: *until,
                settled_at: *settled_at,
            })
            .collect();
        let pictures = self
            .pictures
            .read()
            .expect("membership catalog lock poisoned")
            .iter()
            .map(|(account, (version, picture, settled_at))| WrittenPicture {
                account: account.clone(),
                version: version.count(),
                picture: picture.clone(),
                settled_at: *settled_at,
            })
            .collect();

        snapshots::written(&Written {
            projects,
            leaving,
            pictures,
        })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let kept: Kept = written
            .projects
            .into_iter()
            .map(|each| {
                (
                    each.project.clone(),
                    ProjectMembers {
                        project: ProjectLink::from(each.project),
                        version: Version::of(each.version),
                        members: each
                            .members
                            .into_iter()
                            .map(|member| Member {
                                account: AccountId::from(member.account),
                                role: Role::from(member.role),
                            })
                            .collect(),
                    },
                )
            })
            .collect();
        let leaving: LeavingAccounts = written
            .leaving
            .into_iter()
            .map(|each| {
                (
                    each.account,
                    (Version::of(each.version), each.until, each.settled_at),
                )
            })
            .collect();
        let pictures: Pictures = written
            .pictures
            .into_iter()
            .map(|each| {
                (
                    each.account,
                    (Version::of(each.version), each.picture, each.settled_at),
                )
            })
            .collect();
        *self.write() = kept;
        *self
            .leaving
            .write()
            .expect("membership catalog lock poisoned") = leaving;
        *self
            .pictures
            .write()
            .expect("membership catalog lock poisoned") = pictures;

        Ok(())
    }
}

impl From<Role> for WrittenRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => Self::Owner,
            Role::Author => Self::Author,
            Role::Reader => Self::Reader,
        }
    }
}

impl From<WrittenRole> for Role {
    fn from(written: WrittenRole) -> Self {
        match written {
            WrittenRole::Owner => Self::Owner,
            WrittenRole::Author => Self::Author,
            WrittenRole::Reader => Self::Reader,
        }
    }
}
