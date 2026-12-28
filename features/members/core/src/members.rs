use std::convert::Infallible;
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use indexmap::IndexMap;

use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event,
    EventMetadata, EventName, Version,
};
use thiserror::Error;

pub const KIND: AggregateType = AggregateType::of("members");

const FOUNDED: EventName = EventName::of("FOUNDED");
const JOINED: EventName = EventName::of("JOINED");
const ROLE_CHANGED: EventName = EventName::of("ROLE_CHANGED");
const LEFT: EventName = EventName::of("LEFT");
const REMOVED: EventName = EventName::of("REMOVED");
const DISBANDED: EventName = EventName::of("DISBANDED");
const ABANDONED: EventName = EventName::of("ABANDONED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectLink(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Owner,
    Author,
    Reader,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub account: AccountId,
    pub role: Role,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MembersCommand {
    Found { owner: AccountId },
    Join { account: AccountId, role: Role },
    ChangeRole { account: AccountId, to: Role },
    Leave { account: AccountId },
    Remove { account: AccountId },
    LetGo { account: AccountId },
    Disband,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MembersEvent {
    Founded {
        owner: AccountId,
    },
    Joined {
        account: AccountId,
        role: Role,
    },
    RoleChanged {
        account: AccountId,
        to: Role,
    },
    Left {
        account: AccountId,
    },
    Removed {
        account: AccountId,
    },
    Disbanded,
    Abandoned,
    Snapshotted {
        members: Vec<Member>,
        disbanded: bool,
    },
}

/// Personal data: which accounts are in the project, and their roles.
/// Kept so that each member may do what their role allows.
/// Cleaned up: `let-go-of-deleted-account` lets go of an account once it is deleted.
/// `disband-members-of-deleted-project` clears every member once the project is deleted.
/// Letting an account go collapses the events into one snapshot, so the past events no longer name it.
/// `forget-ended-members` forgets the events 90 days after the members were disbanded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Members {
    project: ProjectLink,
    roles: IndexMap<AccountId, Role>,
    disbanded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MembersError {
    #[error("a project's members must be founded before anyone can join")]
    NotFoundedYet,
    #[error("a project's members are founded once")]
    AlreadyFounded,
    #[error("this account is a member already, in another role")]
    AlreadyMember,
    #[error("this account is not a member of the project")]
    NotMember,
    #[error("a project keeps at least one owner; make someone else an owner first")]
    LastOwner,
    #[error("only an owner of the project changes its members' roles or removes them")]
    NotAnOwner,
    #[error("this project was deleted, so it has no members any more")]
    Disbanded,
}

impl ProjectLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for ProjectLink {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl From<&str> for ProjectLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl FromStr for ProjectLink {
    type Err = Infallible;

    fn from_str(given: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(given))
    }
}

impl Display for ProjectLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl From<&ProjectLink> for AggregateId {
    fn from(project: &ProjectLink) -> Self {
        AggregateId::from(project.to_string())
    }
}

impl Members {
    pub fn members(&self) -> Vec<Member> {
        self.roles
            .iter()
            .map(|(account, role)| Member {
                account: account.clone(),
                role: *role,
            })
            .collect()
    }

    pub fn role_of(&self, account: &AccountId) -> Option<Role> {
        self.roles.get(account).copied()
    }

    fn managed_by(&self, agent: &Agent) -> bool {
        match agent {
            Agent::Account(by) => self.role_of(by) == Some(Role::Owner),
            _ => true,
        }
    }

    /// Whether nobody is left in the project, because the last member left with their deleted account.
    fn is_abandoned(&self) -> bool {
        self.roles.is_empty() && !self.disbanded
    }

    /// Removes a deleted account from the project.
    /// If it was the last owner, the longest-standing other member is made owner first.
    /// If nobody else is in the project, the project is abandoned.
    fn letting_go(&self, account: AccountId) -> Vec<MembersEvent> {
        let Some(successor) = self.roles.keys().find(|other| **other != account) else {
            return vec![MembersEvent::Removed { account }, MembersEvent::Abandoned];
        };
        let mut events = Vec::new();
        if self.is_last_owner(&account) {
            events.push(MembersEvent::RoleChanged {
                account: successor.clone(),
                to: Role::Owner,
            });
        }
        events.push(MembersEvent::Removed { account });

        events
    }

    fn is_last_owner(&self, account: &AccountId) -> bool {
        self.role_of(account) == Some(Role::Owner)
            && self
                .roles
                .values()
                .filter(|role| **role == Role::Owner)
                .count()
                == 1
    }

    fn of(project: ProjectLink, members: &[Member], disbanded: bool) -> Self {
        Self {
            project,
            roles: members
                .iter()
                .map(|member| (member.account.clone(), member.role))
                .collect(),
            disbanded,
        }
    }
}

impl Event for MembersEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Founded { .. } => FOUNDED,
            Self::Joined { .. } => JOINED,
            Self::RoleChanged { .. } => ROLE_CHANGED,
            Self::Left { .. } => LEFT,
            Self::Removed { .. } => REMOVED,
            Self::Disbanded => DISBANDED,
            Self::Abandoned => ABANDONED,
            Self::Snapshotted { .. } => SNAPSHOTTED,
        }
    }

    fn version(&self) -> Version {
        Version::ZERO
    }

    fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshotted { .. })
    }
}

impl Aggregate for Members {
    type Command = MembersCommand;
    type Event = MembersEvent;
    type Error = MembersError;

    const KIND: AggregateType = KIND;

    fn context(&self) -> AggregateContext {
        AggregateContext::default().with(context::PROJECT, self.project.to_string())
    }

    fn begin(command: MembersCommand, _agent: &Agent) -> Result<Vec<MembersEvent>, MembersError> {
        match command {
            MembersCommand::Found { owner } => Ok(vec![MembersEvent::Founded { owner }]),
            MembersCommand::Disband => Ok(vec![MembersEvent::Disbanded]),
            MembersCommand::Join { .. }
            | MembersCommand::ChangeRole { .. }
            | MembersCommand::Leave { .. }
            | MembersCommand::Remove { .. }
            | MembersCommand::LetGo { .. } => Err(MembersError::NotFoundedYet),
        }
    }

    fn from_first(event: &MembersEvent, metadata: &EventMetadata) -> Option<Self> {
        let project = ProjectLink::from(metadata.aggregate.as_str());

        match event {
            MembersEvent::Founded { owner } => Some(Self::of(
                project,
                &[Member {
                    account: owner.clone(),
                    role: Role::Owner,
                }],
                false,
            )),
            MembersEvent::Disbanded => Some(Self::of(project, &[], true)),
            MembersEvent::Snapshotted { members, disbanded } => {
                Some(Self::of(project, members, *disbanded))
            }
            MembersEvent::Joined { .. }
            | MembersEvent::RoleChanged { .. }
            | MembersEvent::Left { .. }
            | MembersEvent::Removed { .. }
            | MembersEvent::Abandoned => None,
        }
    }

    fn decide(
        &self,
        command: MembersCommand,
        agent: &Agent,
    ) -> Result<Vec<MembersEvent>, MembersError> {
        if self.disbanded {
            return match command {
                MembersCommand::Disband => Ok(vec![]),
                _ => Err(MembersError::Disbanded),
            };
        }
        if self.is_abandoned() {
            return match command {
                MembersCommand::Disband => Ok(vec![MembersEvent::Disbanded]),
                MembersCommand::LetGo { .. } => Ok(vec![]),
                _ => Err(MembersError::Disbanded),
            };
        }

        match command {
            MembersCommand::Found { .. } => Err(MembersError::AlreadyFounded),
            MembersCommand::Disband => Ok(vec![MembersEvent::Disbanded]),
            MembersCommand::Join { account, role } => match self.role_of(&account) {
                Some(already) => {
                    if already == role {
                        return Ok(vec![]);
                    }

                    Err(MembersError::AlreadyMember)
                }
                None => Ok(vec![MembersEvent::Joined { account, role }]),
            },
            MembersCommand::ChangeRole { account, to } => {
                if !self.managed_by(agent) {
                    return Err(MembersError::NotAnOwner);
                }
                let Some(already) = self.role_of(&account) else {
                    return Err(MembersError::NotMember);
                };
                if already == to {
                    return Ok(vec![]);
                }
                if self.is_last_owner(&account) {
                    return Err(MembersError::LastOwner);
                }

                Ok(vec![MembersEvent::RoleChanged { account, to }])
            }
            MembersCommand::Leave { account } => {
                if self.role_of(&account).is_none() {
                    return Ok(vec![]);
                }
                if self.is_last_owner(&account) {
                    return Err(MembersError::LastOwner);
                }

                Ok(vec![MembersEvent::Left { account }])
            }
            MembersCommand::Remove { account } => {
                if !self.managed_by(agent) {
                    return Err(MembersError::NotAnOwner);
                }
                if self.role_of(&account).is_none() {
                    return Ok(vec![]);
                }
                if self.is_last_owner(&account) {
                    return Err(MembersError::LastOwner);
                }

                Ok(vec![MembersEvent::Removed { account }])
            }
            MembersCommand::LetGo { account } => {
                if !matches!(agent, Agent::System) {
                    return Err(MembersError::NotAnOwner);
                }
                if self.role_of(&account).is_none() {
                    return Ok(vec![]);
                }

                Ok(self.letting_go(account))
            }
        }
    }

    fn apply(&mut self, event: &MembersEvent, _metadata: &EventMetadata) {
        match event {
            MembersEvent::Founded { .. } | MembersEvent::Abandoned => {}
            MembersEvent::Joined { account, role } => {
                self.roles.insert(account.clone(), *role);
            }
            MembersEvent::RoleChanged { account, to } => {
                if let Some(role) = self.roles.get_mut(account) {
                    *role = *to;
                }
            }
            MembersEvent::Left { account } | MembersEvent::Removed { account } => {
                self.roles.shift_remove(account);
            }
            MembersEvent::Disbanded => {
                self.roles.clear();
                self.disbanded = true;
            }
            MembersEvent::Snapshotted { members, disbanded } => {
                *self = Self::of(self.project.clone(), members, *disbanded)
            }
        }
    }

    fn has_ended(&self) -> bool {
        self.disbanded
    }

    fn snapshot(&self) -> MembersEvent {
        MembersEvent::Snapshotted {
            members: self.members(),
            disbanded: self.disbanded,
        }
    }
}
