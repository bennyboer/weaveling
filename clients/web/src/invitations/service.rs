use gloo_net::http::Request;
use invitations_contract::{
    DeclineInvitationRequest, InvitationPageDTO, InvitationSummaryDTO, InvitationToYouDTO,
    InviteRequest, WorkedWithDTO,
};

use crate::http;
use crate::http::ApiError;
use crate::invitations::listed;
use crate::invitations::listed::{InvitationPage, ListedInvitation, Scope, WorkedWith};
use crate::invitations::to_you;
use crate::invitations::to_you::InvitationToYou;

const INVITATIONS: &str = "/api/invitations";
const MINE: &str = "/api/invitations/mine";
const WORKED_WITH: &str = "/api/invitations/worked-with";
const TURNED_DOWN: &str = "/api/invitations/decline";
const INVITATION: &str = "invitation";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitedInto {
    Instance,
    Project(String),
}

impl InvitedInto {
    fn listing(&self, after: Option<&str>) -> String {
        let asked: Vec<String> = [
            match self {
                Self::Instance => None,
                Self::Project(project) => Some(format!("project={project}")),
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
}

pub async fn list_invitations(
    into: &InvitedInto,
    after: Option<&str>,
) -> Result<InvitationPage, ApiError> {
    let page: InvitationPageDTO = http::parsed(
        http::sent(Request::get(&into.listing(after))).await?,
        INVITATION,
    )
    .await?;

    InvitationPage::of(page)
}

pub async fn listed_invitation(into: &InvitedInto, id: &str) -> Result<ListedInvitation, ApiError> {
    let mut after = None;
    loop {
        let page = list_invitations(into, after.as_deref()).await?;
        if let Some(found) = page
            .invitations
            .into_iter()
            .find(|invitation| invitation.id == id)
        {
            return Ok(found);
        }
        after = Some(page.next.ok_or(ApiError::NotFound(INVITATION))?);
    }
}

pub async fn mine() -> Result<Vec<InvitationToYou>, ApiError> {
    let told: Vec<InvitationToYouDTO> =
        http::parsed(http::sent(Request::get(MINE)).await?, INVITATION).await?;

    to_you::read(told)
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
    accounts: Vec<String>,
    scope: &Scope,
) -> Result<Vec<ListedInvitation>, ApiError> {
    let payload = InviteRequest {
        emails,
        accounts,
        scope: scope.told(),
    };
    let invited: Vec<InvitationSummaryDTO> = http::parsed(
        http::sent_with(Request::post(INVITATIONS), &payload).await?,
        INVITATION,
    )
    .await?;

    invited.into_iter().map(listed::listed).collect()
}

/// The people the inviter works with who may be picked to invite into the project.
pub async fn worked_with(project: &str) -> Result<Vec<WorkedWith>, ApiError> {
    let offered: Vec<WorkedWithDTO> = http::parsed(
        http::sent(Request::get(&format!("{WORKED_WITH}?project={project}"))).await?,
        INVITATION,
    )
    .await?;

    Ok(offered
        .into_iter()
        .map(|offered| WorkedWith {
            account: offered.account,
            name: offered.name,
            projects: offered.projects,
        })
        .collect())
}

pub async fn withdraw(id: &str, on: u64) -> Result<(), ApiError> {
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
    fn the_instance_s_invitations_are_asked_for_bare_and_a_project_s_by_the_project() {
        // expect: the instance's invitations are asked for with no project
        assert_eq!(InvitedInto::Instance.listing(None), "/api/invitations");
        assert_eq!(
            InvitedInto::Instance.listing(Some("invitation_9")),
            "/api/invitations?after=invitation_9"
        );
        // and: a project's are asked for by the project
        let loom = InvitedInto::Project("project_1".to_owned());
        assert_eq!(loom.listing(None), "/api/invitations?project=project_1");
        assert_eq!(
            loom.listing(Some("invitation_9")),
            "/api/invitations?project=project_1&after=invitation_9"
        );
    }
}
