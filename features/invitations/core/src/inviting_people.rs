use std::collections::{BTreeSet, HashMap, HashSet};

use acting::Acting;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent};
use limits::Limit;

use accounts_support::Person;

use crate::catalog::{InvitationSummary, ListedInvitation};
use crate::error::InvitationsError;
use crate::invitations::InvitationsCore;
use crate::scope::{ProjectLink, Role, Scope};

/// How many people may be invited into a project at once, addresses typed and accounts picked together.
pub const MOST_INVITED_AT_ONCE: usize = 20;

/// The members of one project. More are not invited into it, however many are invited already.
pub const MEMBERS_PER_PROJECT: Limit = Limit::of("members of one project", 100);

/// The people with an invitation still open into one project.
pub const OPEN_INVITATIONS_PER_PROJECT: Limit = Limit::of("open invitations", 200);

/// Someone the inviter works with, as the project's share dialog offers them to pick:
/// the account, its name, and the names of the projects the two share now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkedWith {
    pub account: AccountId,
    pub name: String,
    pub projects: Vec<String>,
}

impl InvitationsCore {
    /// Invites people at once: into the instance, for an operator, each address typed;
    /// into a project, for one of its owners, each address typed and each account picked among those
    /// the owner works with, at the address the account is known by, which is never told.
    /// An account whose address was typed too is invited once, by that address, as the owner knows it.
    /// Nobody, more than may be invited at once, or an account nobody may pick, is refused,
    /// before anything is issued; nobody may be picked into the instance.
    pub async fn invite_people(
        &self,
        by: &Acting,
        scope: Scope,
        emails: &[String],
        accounts: &[String],
    ) -> Result<Vec<InvitationSummary>, InvitationsError> {
        crate::inviting_people::assert_not_more_given_than_may_be_invited(
            emails.len() + accounts.len(),
        )?;
        match &scope {
            Scope::Instance => {
                crate::invitations::assert_operator(by)?;
                self.assert_nobody_picked(accounts)?;
            }
            Scope::Project { project, .. } => {
                self.assert_owner_of(by, project).await?;
                self.assert_project_not_deleted(project).await?;
            }
        }
        let mut invited: Vec<(EmailAddress, Option<AccountId>)> = Vec::new();
        for email in emails {
            let address = EmailAddress::new(email)?;
            if !invited.iter().any(|(held, _)| held == &address) {
                invited.push((address, None));
            }
        }
        for person in self.picked_among_worked_with(&by.agent, accounts).await? {
            if !invited.iter().any(|(held, _)| held == &person.email) {
                invited.push((person.email, Some(person.account)));
            }
        }
        crate::inviting_people::assert_may_be_invited_at_once(invited.len())?;
        if let Scope::Project { project, .. } = &scope {
            self.assert_room_in(project, &invited).await?;
        }
        let by_an_operator = match scope {
            Scope::Instance => true,
            Scope::Project { .. } => by.operator,
        };

        let mut issued = Vec::with_capacity(invited.len());
        for (to, for_account) in invited {
            issued.push(
                self.issue(&to, scope.clone(), by_an_operator, for_account, &by.agent)
                    .await?,
            );
        }

        Ok(issued)
    }

    /// Refuses inviting more people into a project than may be invited there at a time,
    /// or than may be its members besides those it has.
    /// The people are counted, not their invitations: someone invited already counts once, however
    /// often they are invited again. How often that is, is held back for each address.
    /// The open invitations counted are listed a moment after each change, so they may lag one or two behind.
    async fn assert_room_in(
        &self,
        project: &ProjectLink,
        invited: &[(EmailAddress, Option<AccountId>)],
    ) -> Result<(), InvitationsError> {
        let open: HashSet<EmailAddress> =
            self.catalog.open_into(project).await?.into_iter().collect();
        let adding = invited.iter().filter(|(to, _)| !open.contains(to)).count();
        OPEN_INVITATIONS_PER_PROJECT.assert_room_for(adding, open.len())?;
        let members = self.access.members_of(project.as_str()).await?.len();

        Ok(MEMBERS_PER_PROJECT.assert_room_for(adding, members)?)
    }

    /// Refuses any account picked, as nobody may be picked into the instance.
    fn assert_nobody_picked(&self, accounts: &[String]) -> Result<(), InvitationsError> {
        if !accounts.is_empty() {
            return Err(InvitationsError::NotWorkedWith);
        }

        Ok(())
    }

    /// Refuses inviting into a project that was deleted.
    async fn assert_project_not_deleted(
        &self,
        project: &ProjectLink,
    ) -> Result<(), InvitationsError> {
        if self
            .projects
            .kept
            .is_deleted(None, project.as_str())
            .await?
        {
            return Err(InvitationsError::ProjectNotThere);
        }

        Ok(())
    }

    /// The accounts picked, by their ids, as they are invited: each must be one the agent works with,
    /// known by its name and address, or it is refused as nobody the agent works with.
    async fn picked_among_worked_with(
        &self,
        agent: &Agent,
        accounts: &[String],
    ) -> Result<Vec<Person>, InvitationsError> {
        if accounts.is_empty() {
            return Ok(Vec::new());
        }
        let worked_with = self.accounts_worked_with(agent).await?;
        let mut picked: Vec<AccountId> = Vec::with_capacity(accounts.len());
        for account in accounts {
            let account = AccountId::from(account.as_str());
            if !picked.contains(&account) {
                picked.push(account);
            }
        }
        if picked
            .iter()
            .any(|account| !worked_with.contains_key(account))
        {
            return Err(InvitationsError::NotWorkedWith);
        }
        let people = self.accounts.people.people(None, &picked).await?;
        if people.len() < picked.len() {
            return Err(InvitationsError::NotWorkedWith);
        }

        Ok(people)
    }

    /// Invites one address into the instance, for an operator, as inviting people does.
    pub async fn invite_to_instance(
        &self,
        by: &Acting,
        to: &str,
    ) -> Result<InvitationSummary, InvitationsError> {
        let mut issued = self
            .invite_people(by, Scope::Instance, &[to.to_owned()], &[])
            .await?;

        Ok(issued.remove(0))
    }

    /// Invites one address into a project, for one of its owners, as inviting people does.
    pub async fn invite_to_project(
        &self,
        by: &Acting,
        project: &str,
        role: Role,
        to: &str,
    ) -> Result<InvitationSummary, InvitationsError> {
        let scope = Scope::Project {
            project: ProjectLink::from(project),
            role,
        };
        let mut issued = self.invite_people(by, scope, &[to.to_owned()], &[]).await?;

        Ok(issued.remove(0))
    }

    /// The people an owner of the project may pick to invite into it: the accounts the owner shares
    /// another project with now, each with the names of the projects they share, by name;
    /// neither the project's members nor anyone with an invitation into it still open.
    pub async fn people_to_pick(
        &self,
        by: &Acting,
        project: &str,
    ) -> Result<Vec<WorkedWith>, InvitationsError> {
        let project = ProjectLink::from(project);
        self.assert_owner_of(by, &project).await?;
        let mut worked_with = self.accounts_worked_with(&by.agent).await?;
        for member in self.access.members_of(project.as_str()).await? {
            worked_with.remove(&member);
        }
        let accounts: Vec<AccountId> = worked_with.keys().cloned().collect();
        let people = self.accounts.people.people(None, &accounts).await?;
        let invited_already = self.catalog.open_into(&project).await?;
        let shared: Vec<ProjectLink> = worked_with
            .values()
            .flatten()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let asked: Vec<&str> = shared.iter().map(ProjectLink::as_str).collect();
        let names = self.projects.names.names_of(None, &asked).await?;
        let named = |project: &ProjectLink| names.get(project.as_str()).cloned();

        let mut offered: Vec<WorkedWith> = people
            .into_iter()
            .filter(|person| !invited_already.contains(&person.email))
            .map(|person| WorkedWith {
                projects: worked_with
                    .get(&person.account)
                    .map(|projects| projects.iter().filter_map(named).collect())
                    .unwrap_or_default(),
                account: person.account,
                name: person.name,
            })
            .collect();
        offered.sort_by(|one, other| one.name.cmp(&other.name));

        Ok(offered)
    }

    /// Invitations just issued, as their owners find them listed, each made for an account picked named so.
    pub async fn listed_as_issued(
        &self,
        issued: Vec<InvitationSummary>,
    ) -> Result<Vec<ListedInvitation>, InvitationsError> {
        self.to_listed_invitations(issued).await
    }

    /// The accounts the agent shares a project with now, each with the projects they share.
    async fn accounts_worked_with(
        &self,
        agent: &Agent,
    ) -> Result<HashMap<AccountId, BTreeSet<ProjectLink>>, InvitationsError> {
        let Agent::Account(account) = agent else {
            return Ok(HashMap::new());
        };
        let mut worked_with: HashMap<AccountId, BTreeSet<ProjectLink>> = HashMap::new();
        for project in self.access.projects_of(account).await? {
            for member in self.access.members_of(&project).await? {
                if &member != account {
                    worked_with
                        .entry(member)
                        .or_default()
                        .insert(ProjectLink::from(project.as_str()));
                }
            }
        }

        Ok(worked_with)
    }
}

/// Refuses more people given than may be invited at once, an address given twice counted twice,
/// before any of them is read, so a long list costs nothing.
fn assert_not_more_given_than_may_be_invited(given: usize) -> Result<(), InvitationsError> {
    if given > MOST_INVITED_AT_ONCE {
        return Err(InvitationsError::TooManyInvited {
            max: MOST_INVITED_AT_ONCE,
            actual: given,
        });
    }

    Ok(())
}

/// Refuses inviting nobody, or more at once than may be invited.
fn assert_may_be_invited_at_once(count: usize) -> Result<(), InvitationsError> {
    if count == 0 {
        return Err(InvitationsError::NobodyInvited);
    }
    if count > MOST_INVITED_AT_ONCE {
        return Err(InvitationsError::TooManyInvited {
            max: MOST_INVITED_AT_ONCE,
            actual: count,
        });
    }

    Ok(())
}
