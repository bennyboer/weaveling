use clock::text;
use invitations_contract::{
    InvitationSummaryDTO, InvitationToYouDTO, ScopeDTO, WorkedWithDTO, decline_reason, role, status,
};
use invitations_core::{
    DeclineReason, InvitationToYou, ListedInvitation, Role, Scope, Status, WorkedWith,
};

pub(crate) fn to_worked_with_dto(offered: &WorkedWith) -> WorkedWithDTO {
    WorkedWithDTO {
        account: offered.account.to_string(),
        name: offered.name.clone(),
        projects: offered.projects.clone(),
    }
}

pub(crate) fn to_you_dto(yours: &InvitationToYou) -> InvitationToYouDTO {
    InvitationToYouDTO {
        id: yours.id.to_string(),
        project: yours.project.to_string(),
        project_name: yours.project_name.clone(),
        role: to_role_name(yours.role).to_owned(),
        invited_by: yours.invited_by.clone(),
        until: text::serialize(yours.until),
    }
}

pub(crate) fn to_summary_dto(listed: &ListedInvitation) -> InvitationSummaryDTO {
    let (told, declined_for) = match listed.status {
        Status::Open => (status::OPEN, None),
        Status::Expired => (status::EXPIRED, None),
        Status::Declined(DeclineReason::AddressHasAccount) => (
            status::DECLINED,
            Some(decline_reason::ADDRESS_HAS_ACCOUNT.to_owned()),
        ),
        Status::Declined(DeclineReason::TurnedDown) => (
            status::DECLINED,
            Some(decline_reason::TURNED_DOWN.to_owned()),
        ),
    };

    InvitationSummaryDTO {
        id: listed.summary.id.to_string(),
        version: listed.summary.version.count(),
        email: listed
            .summary
            .for_account
            .is_none()
            .then(|| listed.summary.to.to_string()),
        account: listed.summary.for_account.as_ref().map(ToString::to_string),
        name: listed.name.clone(),
        issued_at: text::serialize(listed.summary.issued_at),
        until: text::serialize(listed.summary.until),
        status: told.to_owned(),
        declined_for,
        scope: match &listed.summary.scope {
            Scope::Instance => ScopeDTO::Instance,
            Scope::Project { project, role } => ScopeDTO::Project {
                project: project.to_string(),
                role: to_role_name(*role).to_owned(),
            },
        },
    }
}

fn to_role_name(given: Role) -> &'static str {
    match given {
        Role::Owner => role::OWNER,
        Role::Author => role::AUTHOR,
        Role::Reader => role::READER,
    }
}

pub(crate) fn to_role(named: &str) -> Option<Role> {
    match named {
        role::OWNER => Some(Role::Owner),
        role::AUTHOR => Some(Role::Author),
        role::READER => Some(Role::Reader),
        _ => None,
    }
}
