use invitations_contract::{
    InvitationPageDTO, InvitationSummaryDTO, InvitationToYouDTO, ScopeDTO, decline_reason, status,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::accounts::model::AccountId;
use crate::members::model::Role;
use crate::projects::model::ProjectId;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::paged::Page;

crate::shared::ids::id! {
    /// Names an invitation.
    InvitationId
}

/// Where invitations are made into: the instance, or a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitedInto {
    Instance,
    Project(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Open,
    Expired,
    Declined(DeclineReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclineReason {
    AddressHasAccount,
    TurnedDown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Instance,
    Project { project: String, role: Role },
}

impl Scope {
    pub fn told(&self) -> ScopeDTO {
        match self {
            Self::Instance => ScopeDTO::Instance,
            Self::Project { project, role } => ScopeDTO::Project {
                project: project.clone(),
                role: role.named().to_owned(),
            },
        }
    }
}

fn to_scope(told: ScopeDTO) -> Result<Scope, ApiError> {
    match told {
        ScopeDTO::Instance => Ok(Scope::Instance),
        ScopeDTO::Project { project, role } => Ok(Scope::Project {
            role: Role::of(&role).ok_or(ApiError::Unexpected)?,
            project,
        }),
    }
}

/// Whom an invitation was made for: the address typed, or an account picked by its name,
/// whose address is never told; its name is none once the account is deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitedPerson {
    Address(String),
    Account { id: AccountId, name: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedInvitation {
    pub id: InvitationId,
    pub version: u64,
    pub to: InvitedPerson,
    pub issued_at: OffsetDateTime,
    pub until: OffsetDateTime,
    pub status: Status,
    pub scope: Scope,
}

/// Someone the inviter works with, offered to be picked: the account, its name,
/// and the names of the projects the two share now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkedWith {
    pub account: AccountId,
    pub name: String,
    pub projects: Vec<String>,
}

/// One page of invitations.
pub type InvitationPage = Page<ListedInvitation>;

fn moment(written: &str) -> Result<OffsetDateTime, ApiError> {
    OffsetDateTime::parse(written, &Rfc3339).map_err(|_| ApiError::Unexpected)
}

fn to_status(told: &str, declined_for: Option<&str>) -> Result<Status, ApiError> {
    match (told, declined_for) {
        (status::OPEN, None) => Ok(Status::Open),
        (status::EXPIRED, None) => Ok(Status::Expired),
        (status::DECLINED, Some(decline_reason::ADDRESS_HAS_ACCOUNT)) => {
            Ok(Status::Declined(DeclineReason::AddressHasAccount))
        }
        (status::DECLINED, Some(decline_reason::TURNED_DOWN)) => {
            Ok(Status::Declined(DeclineReason::TurnedDown))
        }
        _ => Err(ApiError::Unexpected),
    }
}

pub fn to_listed_invitation(summary: InvitationSummaryDTO) -> Result<ListedInvitation, ApiError> {
    Ok(ListedInvitation {
        scope: to_scope(summary.scope)?,
        status: to_status(&summary.status, summary.declined_for.as_deref())?,
        issued_at: moment(&summary.issued_at)?,
        until: moment(&summary.until)?,
        to: match (summary.email, summary.account) {
            (Some(email), None) => InvitedPerson::Address(email),
            (None, Some(id)) => InvitedPerson::Account {
                id: AccountId::from(id),
                name: summary.name,
            },
            _ => return Err(ApiError::Unexpected),
        },
        id: InvitationId::from(summary.id),
        version: summary.version,
    })
}

pub fn to_invitation_page(page: InvitationPageDTO) -> Result<InvitationPage, ApiError> {
    Ok(InvitationPage {
        items: page
            .invitations
            .into_iter()
            .map(to_listed_invitation)
            .collect::<Result<_, _>>()?,
        next: page.next,
    })
}

/// An invitation sent to the signed-in account, into a project as a role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationToYou {
    pub id: InvitationId,
    pub project: ProjectId,
    pub project_name: Option<String>,
    pub role: Role,
    pub invited_by: Option<String>,
    pub until: OffsetDateTime,
}

pub fn to_invitation_to_you(invitation: InvitationToYouDTO) -> Result<InvitationToYou, ApiError> {
    Ok(InvitationToYou {
        role: Role::of(&invitation.role).ok_or(ApiError::Unexpected)?,
        until: moment(&invitation.until)?,
        id: InvitationId::from(invitation.id),
        project: ProjectId::from(invitation.project),
        project_name: invitation.project_name,
        invited_by: invitation.invited_by,
    })
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn an_invitation_to_grace(status: &str, declined_for: Option<&str>) -> InvitationSummaryDTO {
        InvitationSummaryDTO {
            id: "invitation_1".to_owned(),
            version: 3,
            email: Some("grace@example.com".to_owned()),
            account: None,
            name: None,
            issued_at: "2026-10-23T08:00:00Z".to_owned(),
            until: "2026-10-30T08:00:00Z".to_owned(),
            status: status.to_owned(),
            declined_for: declined_for.map(str::to_owned),
            scope: ScopeDTO::Instance,
        }
    }

    fn the_status(summary: InvitationSummaryDTO) -> Result<Status, ApiError> {
        to_invitation_page(InvitationPageDTO {
            invitations: vec![summary],
            next: None,
        })
        .map(|page| page.items[0].status)
    }

    #[test]
    fn an_invitation_is_listed_as_the_server_told_it() {
        // when: a page of one open invitation is read
        let page = to_invitation_page(InvitationPageDTO {
            invitations: vec![an_invitation_to_grace("open", None)],
            next: Some("invitation_1".to_owned()),
        })
        .expect("a page the server sends is readable");

        // then: it lists the invitation and the next page as told
        assert_eq!(
            page,
            InvitationPage {
                items: vec![ListedInvitation {
                    id: InvitationId::from("invitation_1".to_owned()),
                    version: 3,
                    to: InvitedPerson::Address("grace@example.com".to_owned()),
                    issued_at: datetime!(2026-10-23 08:00 UTC),
                    until: datetime!(2026-10-30 08:00 UTC),
                    status: Status::Open,
                    scope: Scope::Instance,
                }],
                next: Some("invitation_1".to_owned()),
            }
        );
    }

    #[test]
    fn every_status_the_server_tells_is_read_with_why_for_a_decline() {
        // expect: an expired invitation and either kind of declined one read as such
        assert_eq!(
            the_status(an_invitation_to_grace("expired", None)),
            Ok(Status::Expired)
        );
        assert_eq!(
            the_status(an_invitation_to_grace(
                "declined",
                Some("address-has-account")
            )),
            Ok(Status::Declined(DeclineReason::AddressHasAccount))
        );
        assert_eq!(
            the_status(an_invitation_to_grace("declined", Some("turned-down"))),
            Ok(Status::Declined(DeclineReason::TurnedDown))
        );
    }

    #[test]
    fn a_scope_sent_is_read_back_as_it_was() {
        // expect: every scope told and read back is the same
        for scope in [
            Scope::Instance,
            Scope::Project {
                project: "project_1".to_owned(),
                role: Role::Owner,
            },
            Scope::Project {
                project: "project_1".to_owned(),
                role: Role::Reader,
            },
        ] {
            assert_eq!(to_scope(scope.told()), Ok(scope));
        }
        // and: a project's scope is told with its role by name
        assert_eq!(
            Scope::Project {
                project: "project_1".to_owned(),
                role: Role::Author,
            }
            .told(),
            ScopeDTO::Project {
                project: "project_1".to_owned(),
                role: "author".to_owned(),
            }
        );
    }

    #[test]
    fn a_project_s_invitation_tells_the_project_and_the_role_it_invites_as() {
        // given: an invitation to a project as each role
        for (named, told) in [
            ("owner", Role::Owner),
            ("author", Role::Author),
            ("reader", Role::Reader),
        ] {
            let mut summary = an_invitation_to_grace("open", None);
            summary.scope = ScopeDTO::Project {
                project: "project_1".to_owned(),
                role: named.to_owned(),
            };

            // then: it is listed with that project and role
            assert_eq!(
                to_listed_invitation(summary).map(|invitation| invitation.scope),
                Ok(Scope::Project {
                    project: "project_1".to_owned(),
                    role: told,
                })
            );
        }
    }

    #[test]
    fn a_status_or_a_moment_nobody_declared_is_unexpected() {
        // given: an invitation whose last moment is no moment
        let mut broken = an_invitation_to_grace("open", None);
        broken.until = "next week".to_owned();

        // expect: it and any undeclared status, reason or role are unexpected
        for unreadable in [
            an_invitation_to_grace("pending", None),
            an_invitation_to_grace("declined", None),
            an_invitation_to_grace("declined", Some("had a bad day")),
            an_invitation_to_grace("open", Some("address-has-account")),
            an_invitation_to_grace("expired", Some("turned-down")),
            broken,
            InvitationSummaryDTO {
                scope: ScopeDTO::Project {
                    project: "project_1".to_owned(),
                    role: "editor".to_owned(),
                },
                ..an_invitation_to_grace("open", None)
            },
        ] {
            assert_eq!(the_status(unreadable), Err(ApiError::Unexpected));
        }
    }

    fn told_to_you(
        role: &str,
        project_name: Option<&str>,
        invited_by: Option<&str>,
    ) -> InvitationToYouDTO {
        InvitationToYouDTO {
            id: "invitation_1".to_owned(),
            project: "project_1".to_owned(),
            project_name: project_name.map(str::to_owned),
            role: role.to_owned(),
            invited_by: invited_by.map(str::to_owned),
            until: "2026-11-05T08:00:00Z".to_owned(),
        }
    }

    #[test]
    fn an_invitation_to_you_is_read_with_its_project_its_name_its_role_who_invited_and_until_when()
    {
        // expect: each invitation keeps what it was told, named or not
        assert_eq!(
            to_invitation_to_you(told_to_you("author", Some("Shared"), Some("Ada"))),
            Ok(InvitationToYou {
                id: InvitationId::from("invitation_1".to_owned()),
                project: ProjectId::from("project_1".to_owned()),
                project_name: Some("Shared".to_owned()),
                role: Role::Author,
                invited_by: Some("Ada".to_owned()),
                until: datetime!(2026-11-05 08:00 UTC),
            })
        );
        assert_eq!(
            to_invitation_to_you(told_to_you("reader", None, None)),
            Ok(InvitationToYou {
                id: InvitationId::from("invitation_1".to_owned()),
                project: ProjectId::from("project_1".to_owned()),
                project_name: None,
                role: Role::Reader,
                invited_by: None,
                until: datetime!(2026-11-05 08:00 UTC),
            })
        );
    }

    #[test]
    fn a_role_nobody_knows_is_unexpected() {
        // expect: an invitation as an unknown role is unexpected
        assert_eq!(
            to_invitation_to_you(told_to_you("gardener", Some("Shared"), Some("Ada"))),
            Err(ApiError::Unexpected)
        );
    }
}
