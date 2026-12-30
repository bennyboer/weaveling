use async_trait::async_trait;
use eventsourcing::Version;
use inbox::KeptHandler;
use members_core::{MembersCore, ProjectLink};
use messaging::{Failure, Message};
use projects_contract::{
    DELETED, ProjectEventDTO, ProjectRestatedDTO, RESTATED, RESTORED, RestatedStandingDTO, TRASHED,
};
use projects_support::{CopyRebuilders, ProjectCopy};
use transactions::Transaction;

/// The members' copy of which projects are in the trash, rebuilt by the projects telling every project again.
pub const PROJECT_TRASH: ProjectCopy = ProjectCopy::new(
    "member-project-trash",
    &[<RememberTrashedProjectsListener as KeptHandler>::NAME],
    0,
    CopyRebuilders {
        chore: "rebuild-member-lists",
        start: "start-member-rebuilds",
        finish: "finish-member-rebuilds",
    },
);

pub struct RememberTrashedProjectsListener {
    members: MembersCore,
}

impl RememberTrashedProjectsListener {
    pub fn new(members: MembersCore) -> Self {
        Self { members }
    }
}

#[async_trait]
impl KeptHandler for RememberTrashedProjectsListener {
    const NAME: &'static str = "members-remember-trashed-projects";
    const LISTENS_TO: &'static [&'static str] = &[TRASHED, RESTORED, DELETED, RESTATED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        if message.routing.to_string() == RESTATED {
            return self.take_in_restated(transaction, message).await;
        }
        let told = eventpublishing::published_in::<ProjectEventDTO>(message)?;
        let project = ProjectLink::from(told.aggregate.id.as_str());
        let in_the_trash = match told.event.body {
            ProjectEventDTO::Trashed { .. } => true,
            ProjectEventDTO::Restored => false,
            ProjectEventDTO::Deleted => {
                return Ok(self
                    .members
                    .forget_project(Some(transaction), &project, message.occurred_at)
                    .await?);
            }
            _ => return Err("this tells neither a trashing, a restoring nor a deletion".into()),
        };

        Ok(self
            .members
            .remember_trash(
                Some(transaction),
                &project,
                Version::of(told.aggregate.version),
                in_the_trash,
            )
            .await?)
    }
}

impl RememberTrashedProjectsListener {
    /// Keeps whether a project told again is in the trash, or forgets one told again as deleted.
    async fn take_in_restated(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told: ProjectRestatedDTO = message.payload_as()?;
        let project = ProjectLink::from(told.id.as_str());

        match told.standing {
            RestatedStandingDTO::Kept { in_the_trash, .. } => Ok(self
                .members
                .remember_trash(
                    Some(transaction),
                    &project,
                    Version::of(told.version),
                    in_the_trash,
                )
                .await?),
            RestatedStandingDTO::Deleted => Ok(self
                .members
                .forget_project(Some(transaction), &project, message.occurred_at)
                .await?),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use authorizing::{AccessWatch, Act, Authorizer, AuthorizerError, Readable};
    use clock::FixedClock;
    use eventsourcing::{AccountId, Agent, InMemoryEventStore};
    use inbox::{InMemoryInbox, Inboxed};
    use members_catalog::InMemoryMembershipCatalog;
    use members_core::{
        AccountParts, InMemoryAccountPeople, InMemoryKnownProjects, InMemoryTombstones, Member,
        MembersAuthorizer, MembershipCatalog, ProjectMembers, ProjectTrash, Role,
    };
    use messaging::{Listener, RoutingKey};
    use serde_json::json;
    use time::OffsetDateTime;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;

    use members_core::MembersStores;

    struct Telling {
        inner: MembersAuthorizer,
        told: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl Authorizer for Telling {
        async fn may(
            &self,
            within: Option<&mut Transaction>,
            agent: &Agent,
            act: Act,
            project: &str,
        ) -> Result<bool, AuthorizerError> {
            self.inner.may(within, agent, act, project).await
        }

        async fn readable_by(&self, agent: &Agent) -> Result<Readable, AuthorizerError> {
            self.inner.readable_by(agent).await
        }

        fn access_changed(&self, project: &str) {
            self.told
                .lock()
                .expect("nothing panics holding it")
                .push(project.to_owned());
        }

        fn watch_access(&self, project: &str) -> AccessWatch {
            self.inner.watch_access(project)
        }
    }

    struct Bench {
        catalog: Arc<InMemoryMembershipCatalog>,
        projects: Arc<InMemoryKnownProjects>,
        authorizer: Arc<Telling>,
        members: MembersCore,
        listener: Inboxed<RememberTrashedProjectsListener>,
    }

    fn bench_hearing_in(hearings: InMemoryTransactions) -> Bench {
        let catalog = Arc::new(InMemoryMembershipCatalog::new());
        let tombstones = InMemoryTombstones::new();
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let authorizer = Arc::new(Telling {
            inner: MembersAuthorizer::new(catalog.clone(), projects.clone(), projects.clone()),
            told: Mutex::new(Vec::new()),
        });
        let members = MembersCore::new(
            MembersStores {
                store: Arc::new(InMemoryEventStore::new()),
                transactions: Arc::new(InMemoryTransactions::new()),
                catalog: catalog.clone(),
                accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(
                    tombstones.clone(),
                ))),
                projects: projects.clone(),
                tombstones: Arc::new(tombstones),
            },
            authorizer.clone(),
            Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        );

        Bench {
            listener: Inboxed::new(
                RememberTrashedProjectsListener::new(members.clone()),
                Arc::new(hearings),
                Arc::new(InMemoryInbox::new(Arc::new(FixedClock::new(
                    OffsetDateTime::UNIX_EPOCH,
                )))),
            ),
            catalog,
            projects,
            authorizer,
            members,
        }
    }

    fn bench() -> Bench {
        bench_hearing_in(InMemoryTransactions::new())
    }

    fn told(routing: &str, name: &str, version: u64) -> Message {
        eventpublishing::published(
            routing,
            "project",
            "project_1",
            version,
            json!({ "version": 0, "name": name, "until": "1970-01-31T00:00:00Z" }),
            &Agent::Account(AccountId::from("account_ada")),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn a_trashing(version: u64) -> Message {
        told(TRASHED, "TRASHED", version)
    }

    fn a_restoring(version: u64) -> Message {
        told(RESTORED, "RESTORED", version)
    }

    fn a_deletion(version: u64) -> Message {
        told(DELETED, "DELETED", version)
    }

    impl Bench {
        async fn in_the_trash(&self) -> bool {
            self.projects
                .is_in_the_trash(None, "project_1")
                .await
                .expect("asking should succeed")
        }

        fn access_changes_told(&self) -> Vec<String> {
            self.authorizer
                .told
                .lock()
                .expect("nothing panics holding it")
                .clone()
        }
    }

    #[tokio::test]
    async fn a_project_trashed_is_kept_in_the_trash_until_it_is_restored() {
        // given: the listener
        let bench = bench();
        // expect: it hears trashings and restorings
        assert!(
            bench
                .listener
                .hears(&RoutingKey::parse(TRASHED).expect("a declared key"))
        );
        assert!(
            bench
                .listener
                .hears(&RoutingKey::parse(RESTORED).expect("a declared key"))
        );

        // when: a project's trashing is heard
        bench
            .listener
            .handle(&a_trashing(5))
            .await
            .expect("hearing should succeed");
        let then = bench.in_the_trash().await;
        // and: then its restoring
        bench
            .listener
            .handle(&a_restoring(6))
            .await
            .expect("hearing should succeed");

        // then: it was in the trash in between
        assert!(then);
        // and: it is out of it now
        assert!(!bench.in_the_trash().await);
        // and: its access changed each time
        assert_eq!(
            bench.access_changes_told(),
            ["project_1", "project_1"],
            "access changed each time, so open sockets ask again"
        );
    }

    #[tokio::test]
    async fn a_project_deleted_once_its_time_in_the_trash_is_over_leaves_nothing_behind() {
        // given: the listener
        let bench = bench();
        // expect: it hears deletions
        assert!(
            bench
                .listener
                .hears(&RoutingKey::parse(DELETED).expect("a declared key"))
        );

        // when: a project's trashing and then its deletion are heard
        for message in [a_trashing(5), a_deletion(6)] {
            bench
                .listener
                .handle(&message)
                .await
                .expect("hearing should succeed");
        }

        // then: it is not in the trash
        assert!(
            !bench.in_the_trash().await,
            "a deleted project's trash is forgotten, so the table holds only what is in it"
        );
    }

    #[tokio::test]
    async fn an_older_trashing_heard_after_its_restoring_leaves_the_project_out_of_the_trash() {
        // given: the listener
        let bench = bench();

        // when: a project's restoring and then its older trashing are heard
        for message in [a_restoring(6), a_trashing(5)] {
            bench
                .listener
                .handle(&message)
                .await
                .expect("hearing should succeed");
        }

        // then: it is not in the trash
        assert!(!bench.in_the_trash().await);
    }

    #[tokio::test]
    async fn a_hearing_that_does_not_commit_leaves_no_trace_and_tells_nobody() {
        // given: a listener whose hearings do not commit
        let bench = bench_hearing_in(InMemoryTransactions::refusing_commits());

        // when: a project's trashing is heard
        bench
            .listener
            .handle(&a_trashing(5))
            .await
            .expect_err("a hearing that does not commit is not handled");

        // then: it is not in the trash
        assert!(
            !bench.in_the_trash().await,
            "written in the hearing's transaction"
        );
        // and: no change of access is told
        assert!(
            bench.access_changes_told().is_empty(),
            "access is told only once committed"
        );
    }

    #[tokio::test]
    async fn an_author_loses_a_project_to_the_trash_and_its_owner_may_only_restore_it() {
        // given: a project ada owns
        let bench = bench();
        let ada = Agent::Account(AccountId::from("account_ada"));
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning should succeed");
        bench
            .catalog
            .remember(
                &mut transaction,
                &ProjectMembers {
                    project: ProjectLink::from("project_1"),
                    version: Version::of(1),
                    members: vec![Member {
                        account: AccountId::from("account_ada"),
                        role: Role::Owner,
                    }],
                },
            )
            .await
            .expect("remembering should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        // when: its trashing is heard
        bench
            .listener
            .handle(&a_trashing(5))
            .await
            .expect("hearing should succeed");

        // then: ada may not read it
        let authorizer = &bench.authorizer.inner;
        assert!(
            !authorizer
                .may(None, &ada, Act::Read, "project_1")
                .await
                .expect("asking")
        );
        // and: may not manage it
        assert!(
            !authorizer
                .may(None, &ada, Act::Manage, "project_1")
                .await
                .expect("asking"),
            "an owner manages nothing in a project in the trash, its members and invitations as they were"
        );
        // and: may change no role in it
        assert!(
            bench
                .members
                .change_role("project_1", "account_grace", Role::Owner, None, &ada)
                .await
                .is_err(),
            "no role changes in a project in the trash"
        );
        // and: may remove nobody from it
        assert!(
            bench
                .members
                .remove("project_1", "account_ada", None, &ada)
                .await
                .is_err(),
            "nor is anyone removed from it"
        );
        // and: may restore it
        assert!(
            authorizer
                .may(None, &ada, Act::Restore, "project_1")
                .await
                .expect("asking")
        );
    }

    fn restated(version: u64, in_the_trash: bool) -> Message {
        Message::opening(
            RoutingKey::parse(RESTATED).expect("a declared key"),
            json!({
                "id": "project_1",
                "version": version,
                "standing": "kept",
                "name": "The Loom",
                "in_the_trash": in_the_trash,
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[tokio::test]
    async fn a_project_told_again_is_kept_in_the_trash_or_out_of_it_as_told() {
        // given: the listener, which hears projects told again
        let bench = bench();
        assert!(
            bench
                .listener
                .hears(&RoutingKey::parse(RESTATED).expect("a declared key"))
        );

        // when: a project is told again as lying in the trash
        bench
            .listener
            .handle(&restated(5, true))
            .await
            .expect("hearing should succeed");
        let then = bench.in_the_trash().await;
        // and: then as out of it
        bench
            .listener
            .handle(&restated(6, false))
            .await
            .expect("hearing should succeed");

        // then: it was in the trash in between
        assert!(then);
        // and: it is out of it now
        assert!(!bench.in_the_trash().await);
    }
}
