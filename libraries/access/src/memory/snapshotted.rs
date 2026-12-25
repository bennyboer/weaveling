use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryAccess, Kept};
use crate::Role;

#[derive(Serialize, Deserialize)]
struct Written {
    roles: Vec<WrittenRole>,
    leavings: Vec<WrittenLeaving>,
    disbanded: Vec<WrittenDisbanded>,
    trash: Vec<WrittenTrash>,
    operators: Vec<WrittenOperator>,
}

#[derive(Serialize, Deserialize)]
struct WrittenRole {
    project: String,
    member: String,
    version: u64,
    role: Option<WrittenRoleName>,
    #[serde(with = "time::serde::rfc3339::option")]
    gone_at: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize)]
enum WrittenRoleName {
    Owner,
    Author,
    Reader,
}

#[derive(Serialize, Deserialize)]
struct WrittenLeaving {
    project: String,
    member: String,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenDisbanded {
    project: String,
    version: u64,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
struct WrittenTrash {
    project: String,
    version: u64,
    trashed: bool,
}

#[derive(Serialize, Deserialize)]
struct WrittenOperator {
    account: String,
    version: u64,
    operator: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    gone_at: Option<OffsetDateTime>,
}

/// Who holds which role in which project, who left, which projects were disbanded or trashed,
/// and who operates the instance, each with the version it was heard at.
impl Snapshotted for InMemoryAccess {
    fn held(&self) -> Value {
        let kept = self.kept();
        let mut written = Written {
            roles: kept
                .roles
                .iter()
                .map(
                    |((project, member), (version, role, gone_at))| WrittenRole {
                        project: project.clone(),
                        member: member.clone(),
                        version: *version,
                        role: role.map(WrittenRoleName::from),
                        gone_at: *gone_at,
                    },
                )
                .collect(),
            leavings: kept
                .leavings
                .iter()
                .map(|((project, member), version)| WrittenLeaving {
                    project: project.clone(),
                    member: member.clone(),
                    version: *version,
                })
                .collect(),
            disbanded: kept
                .disbanded
                .iter()
                .map(|(project, (version, at))| WrittenDisbanded {
                    project: project.clone(),
                    version: *version,
                    at: *at,
                })
                .collect(),
            trash: kept
                .trash
                .iter()
                .map(|(project, (version, trashed))| WrittenTrash {
                    project: project.clone(),
                    version: *version,
                    trashed: *trashed,
                })
                .collect(),
            operators: kept
                .operators
                .iter()
                .map(|(account, (version, operator, gone_at))| WrittenOperator {
                    account: account.clone(),
                    version: *version,
                    operator: *operator,
                    gone_at: *gone_at,
                })
                .collect(),
        };
        written.roles.sort_by(|one, other| {
            (&one.project, &one.member).cmp(&(&other.project, &other.member))
        });
        written.leavings.sort_by(|one, other| {
            (&one.project, &one.member).cmp(&(&other.project, &other.member))
        });
        written
            .disbanded
            .sort_by(|one, other| one.project.cmp(&other.project));
        written
            .trash
            .sort_by(|one, other| one.project.cmp(&other.project));
        written
            .operators
            .sort_by(|one, other| one.account.cmp(&other.account));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let kept = Kept {
            roles: written
                .roles
                .into_iter()
                .map(|each| {
                    (
                        (each.project, each.member),
                        (each.version, each.role.map(Role::from), each.gone_at),
                    )
                })
                .collect(),
            leavings: written
                .leavings
                .into_iter()
                .map(|each| ((each.project, each.member), each.version))
                .collect(),
            disbanded: written
                .disbanded
                .into_iter()
                .map(|each| (each.project, (each.version, each.at)))
                .collect(),
            trash: written
                .trash
                .into_iter()
                .map(|each| (each.project, (each.version, each.trashed)))
                .collect(),
            operators: written
                .operators
                .into_iter()
                .map(|each| (each.account, (each.version, each.operator, each.gone_at)))
                .collect(),
        };
        *self.kept() = kept;

        Ok(())
    }
}

impl From<Role> for WrittenRoleName {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => Self::Owner,
            Role::Author => Self::Author,
            Role::Reader => Self::Reader,
        }
    }
}

impl From<WrittenRoleName> for Role {
    fn from(written: WrittenRoleName) -> Self {
        match written {
            WrittenRoleName::Owner => Self::Owner,
            WrittenRoleName::Author => Self::Author,
            WrittenRoleName::Reader => Self::Reader,
        }
    }
}
