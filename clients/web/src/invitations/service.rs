use invitations_contract::{
    DeclineInvitationRequest, InvitationPageDTO, InvitationSummaryDTO, InvitationToYouDTO,
    InviteRequest, WorkedWithDTO,
};

use crate::accounts::model::AccountId;
use crate::invitations::model::{
    InvitationId, InvitationPage, InvitationToYou, ListedInvitation, Scope, WorkedWith,
};
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

pub use crate::invitations::model::InvitedInto;

const INVITATIONS: &str = "/api/invitations";
const MINE: &str = "/api/invitations/mine";
const WORKED_WITH: &str = "/api/invitations/worked-with";
const TURNED_DOWN: &str = "/api/invitations/decline";
const INVITATION: &str = "invitation";

fn listing(into: &InvitedInto, after: Option<&str>) -> String {
    let asked: Vec<String> = [
        match into {
            InvitedInto::Instance => None,
            InvitedInto::Project(project) => Some(format!("project={project}")),
        },
        after.map(|after| format!("after={after}")),
    ]
    .into_iter()
    .flatten()
    .collect();

    if asked.is_empty() {
        INVITATIONS.to_owned()
    } else {
        format!("{INVITATIONS}?{}", asked.join("&"))
    }
}

pub async fn list_invitations(
    into: &InvitedInto,
    after: Option<&str>,
) -> Result<InvitationPage, ApiError> {
    let page: InvitationPageDTO = http::got(&listing(into, after), INVITATION).await?;

    crate::invitations::model::to_invitation_page(page)
}

pub async fn listed_invitation(
    into: &InvitedInto,
    id: &InvitationId,
) -> Result<ListedInvitation, ApiError> {
    let mut after = None;
    loop {
        let page = list_invitations(into, after.as_deref()).await?;
        if let Some(found) = page
            .items
            .into_iter()
            .find(|invitation| invitation.id == *id)
        {
            return Ok(found);
        }
        after = Some(page.next.ok_or(ApiError::NotFound(INVITATION))?);
    }
}

pub async fn mine() -> Result<Vec<InvitationToYou>, ApiError> {
    let told: Vec<InvitationToYouDTO> = http::got(MINE, INVITATION).await?;

    told.into_iter()
        .map(crate::invitations::model::to_invitation_to_you)
        .collect()
}

pub async fn decline_by_token(token: &str) -> Result<(), ApiError> {
    let payload = DeclineInvitationRequest {
        token: token.to_owned(),
    };

    http::checked(
        http::sent_with(Request::post(TURNED_DOWN), &payload).await?,
        INVITATION,
    )
    .await
    .map(|_| ())
}

/// Invites several people at once, into the instance or into a project as one role:
/// the addresses typed and, into a project, the accounts picked.
pub async fn invite(
    emails: Vec<String>,
    accounts: Vec<AccountId>,
    scope: &Scope,
) -> Result<Vec<ListedInvitation>, ApiError> {
    let payload = InviteRequest {
        emails,
        accounts: accounts
            .iter()
            .map(|account| account.as_str().to_owned())
            .collect(),
        scope: crate::invitations::model::to_scope_dto(scope),
    };
    let invited: Vec<InvitationSummaryDTO> = http::parsed(
        http::sent_with(Request::post(INVITATIONS), &payload).await?,
        INVITATION,
    )
    .await?;

    invited
        .into_iter()
        .map(crate::invitations::model::to_listed_invitation)
        .collect()
}

/// The people the inviter works with who may be picked to invite into the project.
pub async fn worked_with(project: &str) -> Result<Vec<WorkedWith>, ApiError> {
    let offered: Vec<WorkedWithDTO> =
        http::got(&format!("{WORKED_WITH}?project={project}"), INVITATION).await?;

    Ok(offered
        .into_iter()
        .map(crate::invitations::service::to_worked_with)
        .collect())
}

fn to_worked_with(offered: WorkedWithDTO) -> WorkedWith {
    WorkedWith {
        account: AccountId::from(offered.account),
        name: offered.name,
        projects: offered.projects,
    }
}

pub async fn withdraw(id: &InvitationId, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(
            Request::delete(&format!("{INVITATIONS}/{id}")),
            on,
        ))
        .await?,
        INVITATION,
    )
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_invitations_into_the_instance_are_asked_for_bare_and_those_into_a_project_by_the_project()
     {
        // expect: the instance's invitations are asked for with no project
        assert_eq!(listing(&InvitedInto::Instance, None), "/api/invitations");
        assert_eq!(
            listing(&InvitedInto::Instance, Some("invitation_9")),
            "/api/invitations?after=invitation_9"
        );
        // and: a project's are asked for by the project
        let loom = InvitedInto::Project("project_1".to_owned());
        assert_eq!(listing(&loom, None), "/api/invitations?project=project_1");
        assert_eq!(
            listing(&loom, Some("invitation_9")),
            "/api/invitations?project=project_1&after=invitation_9"
        );
    }
}
