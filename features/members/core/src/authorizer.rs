use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use authorizing::{AccessChanges, AccessWatch, Act, Authorizer, AuthorizerError, Readable};
use eventsourcing::Agent;
use projects_support::{KnownProjects, ProjectTrash};
use transactions::Transaction;

use crate::catalog::MembershipCatalog;
use crate::members::{ProjectLink, Role};

pub struct MembersAuthorizer {
    catalog: Arc<dyn MembershipCatalog>,
    projects: Arc<dyn KnownProjects>,
    trash: Arc<dyn ProjectTrash>,
    changes: AccessChanges,
}

impl MembersAuthorizer {
    /// Members decide by their roles; a project in the trash or deleted is left out.
    pub fn new(
        catalog: Arc<dyn MembershipCatalog>,
        projects: Arc<dyn KnownProjects>,
        trash: Arc<dyn ProjectTrash>,
    ) -> Self {
        Self {
            catalog,
            projects,
            trash,
            changes: AccessChanges::new(),
        }
    }

    /// The same members, telling their changes through `changes`, such as changes broadcast to every instance.
    pub fn telling_through(self, changes: AccessChanges) -> Self {
        Self { changes, ..self }
    }
}

impl Role {
    pub fn permits(self, act: Act) -> bool {
        match self {
            Role::Owner => true,
            Role::Author => matches!(act, Act::Read | Act::Write),
            Role::Reader => act == Act::Read,
        }
    }
}

#[async_trait]
impl Authorizer for MembersAuthorizer {
    async fn may(
        &self,
        mut within: Option<&mut Transaction>,
        agent: &Agent,
        act: Act,
        project: &str,
    ) -> Result<bool, AuthorizerError> {
        match agent {
            Agent::System => Ok(true),
            Agent::Local | Agent::Guest(_) => Ok(false),
            Agent::Account(account) => {
                let project = ProjectLink::from(project);
                let permitted = self
                    .catalog
                    .role_of(within.as_deref_mut(), &project, account)
                    .await
                    .map_err(AuthorizerError::backend)?
                    .is_some_and(|role| role.permits(act));
                if !permitted {
                    return Ok(false);
                }
                if self
                    .projects
                    .is_deleted(within.as_deref_mut(), project.as_str())
                    .await
                    .map_err(AuthorizerError::backend)?
                {
                    return Ok(false);
                }
                if act == Act::Restore {
                    return Ok(true);
                }

                Ok(!self
                    .trash
                    .is_in_the_trash(within, project.as_str())
                    .await
                    .map_err(AuthorizerError::backend)?)
            }
        }
    }

    async fn readable_by(&self, agent: &Agent) -> Result<Readable, AuthorizerError> {
        match agent {
            Agent::System => Ok(Readable::Everything),
            Agent::Local | Agent::Guest(_) => Ok(Readable::Only(BTreeSet::new())),
            Agent::Account(account) => {
                let memberships = self
                    .catalog
                    .memberships_of(None, account)
                    .await
                    .map_err(AuthorizerError::backend)?;
                let projects: Vec<&str> = memberships
                    .iter()
                    .map(|membership| membership.project.as_str())
                    .collect();
                let trashed = self
                    .trash
                    .in_the_trash_among(None, &projects)
                    .await
                    .map_err(AuthorizerError::backend)?;
                let deleted = self
                    .projects
                    .deleted_among(None, &projects)
                    .await
                    .map_err(AuthorizerError::backend)?;

                Ok(Readable::Only(
                    projects
                        .into_iter()
                        .filter(|project| {
                            !trashed.contains(*project) && !deleted.contains(*project)
                        })
                        .map(str::to_owned)
                        .collect::<BTreeSet<String>>(),
                ))
            }
        }
    }

    fn access_changed(&self, project: &str) {
        self.changes.tell(project);
    }

    fn watch_access(&self, project: &str) -> AccessWatch {
        self.changes.watch(project)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Mutex;

    use projects_support::{InMemoryKnownProjects, ProjectsError};
    use tombstones::InMemoryTombstones;

    use eventsourcing::{AccountId, Version};

    use crate::catalog::CatalogError;
    use time::OffsetDateTime;

    use super::*;
    use transactions::{InMemoryTransactions, Transaction, Transactions};

    use crate::catalog::{Leaving, Membership, Pictured, ProjectMembers};

    struct Kept {
        roles: Mutex<Vec<(String, AccountId, Role)>>,
        trashed: Mutex<Vec<String>>,
        down: bool,
        asked_within: Mutex<Vec<&'static str>>,
    }

    #[async_trait]
    impl MembershipCatalog for Kept {
        async fn remember(
            &self,
            _transaction: &mut Transaction,
            _members: &ProjectMembers,
        ) -> Result<(), CatalogError> {
            Ok(())
        }

        async fn remember_leaving(
            &self,
            _transaction: &mut Transaction,
            _account: &AccountId,
            _version: Version,
            _until: Option<OffsetDateTime>,
            _at: OffsetDateTime,
        ) -> Result<(), CatalogError> {
            Ok(())
        }

        async fn forget_leaving_settled_before(
            &self,
            _transaction: &mut Transaction,
            _before: OffsetDateTime,
            _at_most: u64,
        ) -> Result<u64, CatalogError> {
            Ok(0)
        }

        async fn leaving(&self, _accounts: &[AccountId]) -> Result<Vec<Leaving>, CatalogError> {
            Ok(Vec::new())
        }

        async fn remember_picture(
            &self,
            _transaction: &mut Transaction,
            _account: &AccountId,
            _version: Version,
            _picture: Option<&str>,
            _at: OffsetDateTime,
        ) -> Result<(), CatalogError> {
            Ok(())
        }

        async fn forget_pictures_settled_before(
            &self,
            _transaction: &mut Transaction,
            _before: OffsetDateTime,
            _at_most: u64,
        ) -> Result<u64, CatalogError> {
            Ok(0)
        }

        async fn pictures(&self, _accounts: &[AccountId]) -> Result<Vec<Pictured>, CatalogError> {
            Ok(Vec::new())
        }

        async fn role_of(
            &self,
            within: Option<&mut Transaction>,
            project: &ProjectLink,
            account: &AccountId,
        ) -> Result<Option<Role>, CatalogError> {
            if within.is_some() {
                self.asked_within
                    .lock()
                    .expect("never poisoned")
                    .push("role");
            }
            if self.down {
                return Err(CatalogError::Backend("the list is down".into()));
            }

            Ok(self
                .roles
                .lock()
                .expect("never poisoned")
                .iter()
                .find(|(kept, member, _)| kept == project.as_str() && member == account)
                .map(|(_, _, role)| *role))
        }

        async fn memberships_of(
            &self,
            _within: Option<&mut Transaction>,
            account: &AccountId,
        ) -> Result<Vec<Membership>, CatalogError> {
            if self.down {
                return Err(CatalogError::Backend("the list is down".into()));
            }

            Ok(self
                .roles
                .lock()
                .expect("never poisoned")
                .iter()
                .filter(|(_, member, _)| member == account)
                .map(|(project, _, role)| Membership {
                    project: ProjectLink::from(project.as_str()),
                    role: *role,
                })
                .collect())
        }

        async fn forget_member_list(
            &self,
            _transaction: &mut Transaction,
            _project: &ProjectLink,
        ) -> Result<(), CatalogError> {
            Ok(())
        }

        async fn projects_after(
            &self,
            _after: Option<ProjectLink>,
            _at_most: usize,
        ) -> Result<Vec<ProjectLink>, CatalogError> {
            Ok(Vec::new())
        }

        async fn count(&self) -> Result<u64, CatalogError> {
            Ok(0)
        }
    }

    #[async_trait]
    impl ProjectTrash for Kept {
        async fn in_the_trash_among(
            &self,
            within: Option<&mut Transaction>,
            projects: &[&str],
        ) -> Result<HashSet<String>, ProjectsError> {
            if within.is_some() {
                self.asked_within
                    .lock()
                    .expect("never poisoned")
                    .push("trash");
            }

            Ok(self
                .trashed
                .lock()
                .expect("never poisoned")
                .iter()
                .filter(|trashed| projects.contains(&trashed.as_str()))
                .cloned()
                .collect())
        }
    }

    fn authorizing(kept: Arc<Kept>) -> MembersAuthorizer {
        authorizing_beside(
            kept,
            Arc::new(InMemoryKnownProjects::new(InMemoryTombstones::new())),
        )
    }

    fn authorizing_beside(
        kept: Arc<Kept>,
        projects: Arc<InMemoryKnownProjects>,
    ) -> MembersAuthorizer {
        MembersAuthorizer::new(kept.clone(), projects, kept)
    }

    fn ada() -> AccountId {
        AccountId::from("account_ada")
    }

    fn an_authorizer(roles: Vec<(&str, AccountId, Role)>) -> MembersAuthorizer {
        authorizing(Arc::new(Kept {
            roles: Mutex::new(
                roles
                    .into_iter()
                    .map(|(project, account, role)| (project.to_owned(), account, role))
                    .collect(),
            ),
            trashed: Mutex::new(Vec::new()),
            down: false,
            asked_within: Mutex::new(Vec::new()),
        }))
    }

    fn an_authorizer_with_trashed(
        roles: Vec<(&str, AccountId, Role)>,
        trashed: &[&str],
    ) -> MembersAuthorizer {
        authorizing(Arc::new(Kept {
            roles: Mutex::new(
                roles
                    .into_iter()
                    .map(|(project, account, role)| (project.to_owned(), account, role))
                    .collect(),
            ),
            trashed: Mutex::new(
                trashed
                    .iter()
                    .map(|project| (*project).to_owned())
                    .collect(),
            ),
            down: false,
            asked_within: Mutex::new(Vec::new()),
        }))
    }

    async fn allowed(authorizer: &MembersAuthorizer, agent: &Agent, project: &str) -> Vec<Act> {
        let mut allowed = Vec::new();
        for act in [Act::Read, Act::Write, Act::Manage, Act::Restore] {
            if authorizer
                .may(None, agent, act, project)
                .await
                .expect("asking should succeed")
            {
                allowed.push(act);
            }
        }
        allowed
    }

    #[tokio::test]
    async fn an_owner_does_everything_an_author_reads_and_writes_a_reader_reads() {
        for (role, acts) in [
            (
                Role::Owner,
                vec![Act::Read, Act::Write, Act::Manage, Act::Restore],
            ),
            (Role::Author, vec![Act::Read, Act::Write]),
            (Role::Reader, vec![Act::Read]),
        ] {
            // given: ada in a project in each role
            let authorizer = an_authorizer(vec![("project_1", ada(), role)]);

            // expect: she may do what the role allows
            assert_eq!(
                allowed(&authorizer, &Agent::Account(ada()), "project_1").await,
                acts,
                "{role:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_project_in_the_trash_is_read_written_and_managed_by_nobody_and_restored_by_its_owners()
     {
        for (role, acts) in [
            (Role::Owner, vec![Act::Restore]),
            (Role::Author, vec![]),
            (Role::Reader, vec![]),
        ] {
            // given: ada in a project in the trash in each role
            let authorizer =
                an_authorizer_with_trashed(vec![("project_1", ada(), role)], &["project_1"]);

            // expect: she may only restore it, and only as owner
            assert_eq!(
                allowed(&authorizer, &Agent::Account(ada()), "project_1").await,
                acts,
                "{role:?}: only an owner may restore what is in the trash"
            );
        }
    }

    #[tokio::test]
    async fn a_deleted_project_is_read_written_managed_and_restored_by_nobody() {
        // given: ada owning two projects, one of them in the trash and then deleted
        let kept = Arc::new(Kept {
            roles: Mutex::new(vec![
                ("project_1".to_owned(), ada(), Role::Owner),
                ("project_2".to_owned(), ada(), Role::Owner),
            ]),
            trashed: Mutex::new(Vec::new()),
            down: false,
            asked_within: Mutex::new(Vec::new()),
        });
        let projects = Arc::new(InMemoryKnownProjects::new(InMemoryTombstones::new()));
        let transactions = InMemoryTransactions::new();
        let mut deleting = transactions
            .begin()
            .await
            .expect("beginning should succeed");
        projects
            .forget(&mut deleting, "project_1", OffsetDateTime::UNIX_EPOCH)
            .await
            .expect("forgetting should succeed");
        deleting.finish().await.expect("finishing should succeed");
        let authorizer = authorizing_beside(kept, projects);

        // expect: she may do nothing in it, though she is still listed as its owner
        assert!(
            allowed(&authorizer, &Agent::Account(ada()), "project_1")
                .await
                .is_empty(),
            "a deletion heard before the members are disbanded leaves nobody in"
        );
        // and: she reads only the other
        assert_eq!(
            authorizer
                .readable_by(&Agent::Account(ada()))
                .await
                .expect("asking should succeed"),
            Readable::Only(BTreeSet::from(["project_2".to_owned()]))
        );
    }

    #[tokio::test]
    async fn the_application_still_acts_on_a_project_in_the_trash() {
        // given: a project in the trash
        let authorizer = an_authorizer_with_trashed(vec![], &["project_1"]);

        // expect: the application may do everything in it
        assert_eq!(
            allowed(&authorizer, &Agent::System, "project_1").await,
            vec![Act::Read, Act::Write, Act::Manage, Act::Restore],
            "the purge deletes it as the system"
        );
    }

    #[tokio::test]
    async fn a_project_in_the_trash_is_readable_by_nobody() {
        // given: ada owning two projects, one of them in the trash
        let authorizer = an_authorizer_with_trashed(
            vec![
                ("project_1", ada(), Role::Owner),
                ("project_2", ada(), Role::Owner),
            ],
            &["project_1"],
        );

        // expect: she reads only the other
        assert_eq!(
            authorizer
                .readable_by(&Agent::Account(ada()))
                .await
                .expect("asking should succeed"),
            Readable::Only(BTreeSet::from(["project_2".to_owned()]))
        );
    }

    #[tokio::test]
    async fn an_account_may_do_nothing_in_a_project_it_is_not_in() {
        // given: ada in one project and grace in another
        let authorizer = an_authorizer(vec![
            ("project_1", ada(), Role::Owner),
            ("project_2", AccountId::from("account_grace"), Role::Owner),
        ]);

        // expect: ada may do nothing in grace's project
        assert!(
            allowed(&authorizer, &Agent::Account(ada()), "project_2")
                .await
                .is_empty()
        );
        // and: nothing in a project nobody is in
        assert!(
            allowed(&authorizer, &Agent::Account(ada()), "project_3")
                .await
                .is_empty()
        );
    }

    #[tokio::test]
    async fn on_a_server_the_application_may_act_and_nobody_unsigned_may() {
        // given: a project nobody is in
        let authorizer = an_authorizer(vec![]);

        // expect: the application may do everything in it
        assert_eq!(
            allowed(&authorizer, &Agent::System, "project_1").await,
            vec![Act::Read, Act::Write, Act::Manage, Act::Restore]
        );
        // and: nobody unsigned may do anything
        assert!(
            allowed(&authorizer, &Agent::Local, "project_1")
                .await
                .is_empty()
        );
    }

    #[tokio::test]
    async fn asked_in_a_transaction_it_reads_the_role_and_the_trash_there() {
        // given: ada owning a project
        let kept = Arc::new(Kept {
            roles: Mutex::new(vec![("project_1".to_owned(), ada(), Role::Owner)]),
            trashed: Mutex::new(Vec::new()),
            down: false,
            asked_within: Mutex::new(Vec::new()),
        });
        let authorizer = authorizing(kept.clone());
        // and: a transaction held by whoever asks
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning should succeed");

        // when: it asks whether she may write there
        let may = authorizer
            .may(
                Some(&mut transaction),
                &Agent::Account(ada()),
                Act::Write,
                "project_1",
            )
            .await
            .expect("asking should succeed");

        // then: she may, and both her role and the trash were read in the transaction
        assert!(may);
        assert_eq!(
            *kept.asked_within.lock().expect("never poisoned"),
            vec!["role", "trash"],
            "a listener holding a transaction must not need a second connection to ask"
        );
    }

    #[tokio::test]
    async fn a_list_that_cannot_be_asked_is_a_failure_not_a_no() {
        // given: a list of members that is down
        let authorizer = authorizing(Arc::new(Kept {
            roles: Mutex::new(vec![]),
            trashed: Mutex::new(Vec::new()),
            down: true,
            asked_within: Mutex::new(Vec::new()),
        }));

        // expect: asking what an account may do fails
        assert!(
            authorizer
                .may(None, &Agent::Account(ada()), Act::Read, "project_1")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn an_account_reads_every_project_it_is_in_whatever_its_role_and_no_other() {
        // given: ada in two projects in different roles and grace in a third
        let authorizer = an_authorizer(vec![
            ("project_1", ada(), Role::Reader),
            ("project_2", ada(), Role::Owner),
            ("project_3", AccountId::from("account_grace"), Role::Owner),
        ]);

        // expect: ada reads her two
        assert_eq!(
            authorizer
                .readable_by(&Agent::Account(ada()))
                .await
                .expect("asking should succeed"),
            Readable::Only(BTreeSet::from([
                "project_1".to_owned(),
                "project_2".to_owned()
            ]))
        );
    }

    #[tokio::test]
    async fn on_a_server_the_application_reads_everything_and_nobody_unsigned_anything() {
        // given: a project
        let authorizer = an_authorizer(vec![("project_1", ada(), Role::Owner)]);

        // expect: the application reads everything
        assert_eq!(
            authorizer
                .readable_by(&Agent::System)
                .await
                .expect("nothing to ask"),
            Readable::Everything
        );
        // and: nobody unsigned reads anything
        assert_eq!(
            authorizer
                .readable_by(&Agent::Local)
                .await
                .expect("nothing to ask"),
            Readable::Only(BTreeSet::new())
        );
    }

    #[tokio::test]
    async fn a_list_that_cannot_be_asked_is_a_failure_not_nothing_to_read() {
        // given: a list of members that is down
        let authorizer = authorizing(Arc::new(Kept {
            roles: Mutex::new(vec![]),
            trashed: Mutex::new(Vec::new()),
            down: true,
            asked_within: Mutex::new(Vec::new()),
        }));

        // expect: asking what an account may read fails
        assert!(
            authorizer
                .readable_by(&Agent::Account(ada()))
                .await
                .is_err()
        );
    }
}
