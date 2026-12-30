use std::slice;
use std::sync::Arc;

use accounts_support::{AccountPeople, KnownAccounts, Person};
use authorizing::{AccessWatch, Act, Authorizer, Verdict};
use clock::Clock;
use eventsourcing::{AccountId, Agent, EventStore, ServiceError, Standing, Version};
use projects_support::KnownProjects;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::catalog::{Membership, MembershipCatalog, ProjectMembers};
use crate::error::MembersCoreError;
use crate::members::{Member, MembersCommand, MembersError, MembersEvent, ProjectLink, Role};
use crate::service::MembersService;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedMember {
    pub account: AccountId,
    pub role: Role,
    pub name: Option<String>,
    pub email: Option<String>,
    pub leaving_until: Option<OffsetDateTime>,
    pub picture: Option<String>,
}

/// What members keeps of its own: its events, its list, the tombstones of what died, and the transactions they are written in.
pub struct MembersStores {
    pub store: Arc<dyn EventStore<MembersEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn MembershipCatalog>,
    pub accounts: AccountParts,
    pub projects: Arc<dyn KnownProjects>,
    pub tombstones: Arc<dyn Tombstones>,
}

/// What members keeps of the accounts: how it is written, and the names and addresses it reads.
#[derive(Clone)]
pub struct AccountParts {
    pub kept: Arc<dyn KnownAccounts>,
    pub people: Arc<dyn AccountPeople>,
}

impl AccountParts {
    /// One store of what is kept of the accounts, handed over as each part members reads.
    pub fn of<T: KnownAccounts + AccountPeople + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            people: store,
        }
    }
}

#[derive(Clone)]
pub struct MembersCore {
    service: MembersService,
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn MembershipCatalog>,
    accounts: AccountParts,
    projects: Arc<dyn KnownProjects>,
    tombstones: Arc<dyn Tombstones>,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
}

impl MembersCore {
    pub fn new(
        stores: MembersStores,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let MembersStores {
            store,
            transactions,
            catalog,
            accounts,
            projects,
            tombstones,
        } = stores;

        Self {
            service: MembersService::new(store, clock.clone()),
            transactions,
            catalog,
            accounts,
            projects,
            tombstones,
            authorizer,
            clock,
        }
    }

    pub async fn members(
        &self,
        project: &str,
        agent: &Agent,
    ) -> Result<Standing<Vec<ListedMember>>, MembersCoreError> {
        let project = ProjectLink::from(project);
        self.assert_may(agent, Act::Read, &project).await?;
        let standing = self.service.latest(None, &project).await?;

        self.to_listed_members(
            &project,
            Standing {
                state: standing.state.members(),
                version: standing.version,
            },
            agent,
        )
        .await
    }

    pub async fn change_role(
        &self,
        project: &str,
        account: &str,
        to: Role,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Vec<ListedMember>>, MembersCoreError> {
        let project = ProjectLink::from(project);
        self.assert_may(agent, Act::Manage, &project).await?;
        let account = AccountId::from(account);
        self.assert_not_leaving(&account).await?;
        let members = self
            .carry_out(
                &project,
                MembersCommand::ChangeRole { account, to },
                expected,
                agent,
            )
            .await?;

        self.to_listed_members(&project, members, agent).await
    }

    pub async fn remove(
        &self,
        project: &str,
        account: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Vec<Member>>, MembersCoreError> {
        let project = ProjectLink::from(project);
        self.assert_may(agent, Act::Manage, &project).await?;

        self.carry_out(
            &project,
            MembersCommand::Remove {
                account: AccountId::from(account),
            },
            expected,
            agent,
        )
        .await
    }

    pub async fn leave(
        &self,
        project: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<(), MembersCoreError> {
        let account = self.leaving_account(agent)?;
        let project = ProjectLink::from(project);
        self.assert_member_of(&project, account).await?;

        self.carry_out(
            &project,
            MembersCommand::Leave {
                account: account.clone(),
            },
            expected,
            agent,
        )
        .await?;

        Ok(())
    }

    pub async fn join(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &str,
        role: Role,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let account = AccountId::from(account);
            if !self
                .accounts
                .kept
                .deleted_among(Some(&mut *transaction), std::slice::from_ref(&account))
                .await?
                .is_empty()
            {
                return Ok(());
            }
            match self
                .service
                .carry_out(
                    transaction,
                    &ProjectLink::from(project),
                    MembersCommand::Join { account, role },
                    None,
                    &Agent::System,
                )
                .await
            {
                Err(MembersCoreError::Events(ServiceError::Refused(
                    MembersError::AlreadyMember | MembersError::Disbanded,
                ))) => {}
                joined => {
                    joined?;
                }
            }

            Ok(())
        })
    }

    pub async fn disband(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.service
                .disband(transaction, &ProjectLink::from(project), &Agent::System)
                .await?;

            Ok(())
        })
    }

    pub async fn found(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        owner: &str,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.service
                .found(
                    transaction,
                    &ProjectLink::from(project),
                    AccountId::from(owner),
                    &Agent::System,
                )
                .await?;

            Ok(())
        })
    }

    pub async fn remember_person(
        &self,
        within: Option<&mut Transaction>,
        person: &Person,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.accounts
                .kept
                .remember_name(transaction, &person.account, &person.name)
                .await?;
            self.accounts
                .kept
                .remember_address(transaction, &person.account, &person.email)
                .await?;

            Ok(())
        })
    }

    /// Stores until when an account is leaving.
    /// It is none if the account is kept after all.
    /// The accounts feature reports this with the account's version.
    pub async fn remember_leaving(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
        until: Option<OffsetDateTime>,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_leaving(transaction, account, version, until, self.clock.now())
                .await?;

            Ok(())
        })
    }

    /// Stores which picture an account shows.
    /// It is none if the account removed its picture.
    /// The accounts feature reports this with the account's version.
    pub async fn remember_picture(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
        picture: Option<String>,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_picture(
                    transaction,
                    account,
                    version,
                    picture.as_deref(),
                    self.clock.now(),
                )
                .await?;

            Ok(())
        })
    }

    /// Forgets the accounts that stopped leaving, and the tombstones of projects deleted, before the given time.
    /// By then, no message about their leaving or their trash can be retried any more.
    /// Forgets whole the members of projects disbanded before the time given, at most `at_most` of them:
    /// their events, the mark of when they ended and the version they were listed at.
    /// Tells how many it looked at.
    pub async fn forget_ended_members(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, MembersCoreError> {
        let due = self.service.ended_before(before, at_most).await?;
        for project in &due {
            transactions::retrying!(&*self.transactions, |transaction| {
                if self
                    .service
                    .forget_if_ended_before(transaction, project, before)
                    .await?
                {
                    self.catalog
                        .forget_member_list(transaction, project)
                        .await?;
                }

                Ok::<_, MembersCoreError>(())
            })?;
        }

        Ok(u64::try_from(due.len()).unwrap_or(u64::MAX))
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, MembersCoreError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let leaving = self
                .catalog
                .forget_leaving_settled_before(transaction, before, at_most)
                .await?;
            let pictures = self
                .catalog
                .forget_pictures_settled_before(transaction, before, at_most)
                .await?;
            let laid = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;

            Ok::<_, MembersCoreError>(leaving + pictures + laid)
        })
    }

    /// Removes a deleted account from every project it is in, as of its version, and forgets who it was.
    /// Its picture is forgotten as of that version too, so a late picture message cannot bring it back.
    /// Where it was the last owner, the longest-standing other member is made owner.
    /// A project it was alone in is abandoned.
    pub async fn let_go_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let memberships = self
                .catalog
                .memberships_of(Some(&mut *transaction), account)
                .await?;
            for membership in &memberships {
                self.let_go_in(transaction, &membership.project, account)
                    .await?;
            }
            self.accounts
                .kept
                .forget(transaction, account, self.clock.now())
                .await?;
            self.catalog
                .remember_leaving(transaction, account, version, None, self.clock.now())
                .await?;
            self.catalog
                .remember_picture(transaction, account, version, None, self.clock.now())
                .await?;

            Ok(())
        })
    }

    /// Lets a deleted account go of one project, as the system; a project disbanded already lets nobody go.
    async fn let_go_in(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        account: &AccountId,
    ) -> Result<(), MembersCoreError> {
        match self
            .service
            .carry_out(
                transaction,
                project,
                MembersCommand::LetGo {
                    account: account.clone(),
                },
                None,
                &Agent::System,
            )
            .await
        {
            Err(MembersCoreError::Events(ServiceError::Refused(MembersError::Disbanded))) => {}
            let_go => {
                let_go?;
                self.service.compact(transaction, project).await?;
            }
        }

        Ok(())
    }

    /// Keeps a project's members in the list as they stand now.
    /// A member whose account was deleted is let go first, as the deletion was heard before they were listed.
    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let mut standing = self
                .service
                .latest(Some(&mut *transaction), project)
                .await?;
            let members: Vec<AccountId> = standing
                .state
                .members()
                .into_iter()
                .map(|member| member.account)
                .collect();
            let mut deleted: Vec<AccountId> = self
                .accounts
                .kept
                .deleted_among(Some(&mut *transaction), &members)
                .await?
                .into_iter()
                .collect();
            if !deleted.is_empty() {
                deleted.sort_by_key(ToString::to_string);
                for account in &deleted {
                    self.let_go_in(transaction, project, account).await?;
                }
                standing = self
                    .service
                    .latest(Some(&mut *transaction), project)
                    .await?;
            }
            self.catalog
                .remember(
                    transaction,
                    &ProjectMembers::of(project.clone(), standing.version, &standing.state),
                )
                .await?;
            let authorizer = self.authorizer.clone();
            let changed = project.as_str().to_owned();
            transaction.after_commit(async move { authorizer.access_changed(&changed) });

            Ok(())
        })
    }

    /// The projects whose members were recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn recorded_projects_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<ProjectLink>, MembersCoreError> {
        let after = after.map(ProjectLink::from);

        self.service.projects_after(after.as_ref(), at_most).await
    }

    /// The projects whose members are listed, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_projects_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<ProjectLink>, MembersCoreError> {
        Ok(self
            .catalog
            .projects_after(after.map(ProjectLink::from), at_most)
            .await?)
    }

    /// How many projects have their members listed, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, MembersCoreError> {
        Ok(self.catalog.count().await?)
    }

    /// Lists a project's members again from their stream, for a rebuild.
    /// The members of a project whose stream is gone are forgotten.
    pub async fn recatalogue(&self, project: &str) -> Result<(), MembersCoreError> {
        let project = ProjectLink::from(project);
        let recorded = self.service.latest_if_any(&project).await?.is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue(Some(transaction), &project).await?;
            } else {
                self.catalog
                    .forget_member_list(transaction, &project)
                    .await?;
                let authorizer = self.authorizer.clone();
                let changed = project.as_str().to_owned();
                transaction.after_commit(async move { authorizer.access_changed(&changed) });
            }

            Ok::<_, MembersCoreError>(())
        })
    }

    pub async fn remember_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.projects
                .remember_trash(transaction, project.as_str(), in_the_trash, version)
                .await?;
            let authorizer = self.authorizer.clone();
            let changed = project.as_str().to_owned();
            transaction.after_commit(async move { authorizer.access_changed(&changed) });

            Ok(())
        })
    }

    /// Forgets whether a deleted project was in the trash, and lays a tombstone at the time it was deleted,
    /// or when it is heard if that is later. Nobody may act in it from then on, and a trashing heard late changes nothing.
    pub async fn forget_project(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), MembersCoreError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.projects
                .forget(transaction, project.as_str(), at.max(self.clock.now()))
                .await?;
            let authorizer = self.authorizer.clone();
            let changed = project.as_str().to_owned();
            transaction.after_commit(async move { authorizer.access_changed(&changed) });

            Ok(())
        })
    }

    pub async fn memberships(&self, agent: &Agent) -> Result<Vec<Membership>, MembersCoreError> {
        match agent {
            Agent::Account(account) => Ok(self.catalog.memberships_of(None, account).await?),
            _ => Ok(Vec::new()),
        }
    }

    pub async fn may_follow(&self, agent: &Agent, project: &str) -> Result<bool, MembersCoreError> {
        Ok(self.authorizer.may(None, agent, Act::Read, project).await?)
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }

    pub fn may_hear(&self, agent: &Agent, about: &str) -> bool {
        matches!(agent, Agent::Account(follower) if follower.as_str() == about)
    }

    async fn carry_out(
        &self,
        project: &ProjectLink,
        command: MembersCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Vec<Member>>, MembersCoreError> {
        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.service
                    .carry_out(transaction, project, command.clone(), expected, agent)
                    .await
            }
        )?;
        let standing = self.service.latest(None, project).await?;

        Ok(Standing {
            state: standing.state.members(),
            version: standing.version,
        })
    }

    async fn to_listed_members(
        &self,
        project: &ProjectLink,
        members: Standing<Vec<Member>>,
        agent: &Agent,
    ) -> Result<Standing<Vec<ListedMember>>, MembersCoreError> {
        let Standing {
            state: members,
            version,
        } = members;
        let accounts: Vec<AccountId> = members
            .iter()
            .map(|member| member.account.clone())
            .collect();
        let people = self.accounts.people.people(None, &accounts).await?;
        let leaving = self.catalog.leaving(&accounts).await?;
        let pictures = self.catalog.pictures(&accounts).await?;
        let owning = self
            .authorizer
            .may(None, agent, Act::Manage, project.as_str())
            .await?;

        let state = members
            .into_iter()
            .map(|member| {
                let person = people
                    .iter()
                    .find(|person| person.account == member.account);

                ListedMember {
                    name: person.map(|person| person.name.clone()),
                    email: person
                        .filter(|_| owning)
                        .map(|person| person.email.as_str().to_owned()),
                    leaving_until: leaving
                        .iter()
                        .find(|gone| gone.account == member.account)
                        .map(|gone| gone.until),
                    picture: pictures
                        .iter()
                        .find(|pictured| pictured.account == member.account)
                        .map(|pictured| pictured.picture.clone()),
                    account: member.account,
                    role: member.role,
                }
            })
            .collect();

        Ok(Standing { state, version })
    }

    /// Refuses unless the agent may act so on the project: a member who may read it but not act
    /// so is told they are no owner, and to anyone else the project is not there.
    async fn assert_may(
        &self,
        agent: &Agent,
        act: Act,
        project: &ProjectLink,
    ) -> Result<(), MembersCoreError> {
        match self
            .authorizer
            .verdict(None, agent, act, project.as_str())
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(MembersCoreError::NotAnOwner),
            Verdict::NotThere => Err(MembersCoreError::ProjectNotThere),
        }
    }

    /// Refuses a change to the role of an account that asked to be deleted.
    async fn assert_not_leaving(&self, account: &AccountId) -> Result<(), MembersCoreError> {
        if !self
            .catalog
            .leaving(slice::from_ref(account))
            .await?
            .is_empty()
        {
            return Err(MembersCoreError::Leaving);
        }

        Ok(())
    }

    /// The account that leaves; only an account is ever a member, so anyone else is refused as none.
    fn leaving_account<'a>(&self, agent: &'a Agent) -> Result<&'a AccountId, MembersCoreError> {
        let Agent::Account(account) = agent else {
            return Err(MembersCoreError::Events(ServiceError::Refused(
                MembersError::NotMember,
            )));
        };

        Ok(account)
    }

    /// Refuses unless the account is a member of the project; to anyone else it is not there.
    async fn assert_member_of(
        &self,
        project: &ProjectLink,
        account: &AccountId,
    ) -> Result<(), MembersCoreError> {
        let members = self
            .service
            .latest_if_any(project)
            .await?
            .ok_or(MembersCoreError::ProjectNotThere)?
            .state;
        if members.role_of(account).is_none() {
            return Err(MembersCoreError::ProjectNotThere);
        }

        Ok(())
    }
}
