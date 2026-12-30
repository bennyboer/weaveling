use std::sync::Arc;

use authorizing::Authorizer;
use chores::{ChoreLeases, InMemoryChoreLeases};
use clock::Clock;
use eventsourcing::{EventStore, ForgetEndedStreams};
use inbox::{Hearing, InMemoryInbox, Inbox};
use live::{BroadcastChangesListener, Broadcaster};
use members_catalog::InMemoryMembershipCatalog;
use members_contract::EVERY_MEMBERS;
use members_core::{
    AccountParts, InMemoryAccountPeople, InMemoryKnownProjects, KnownProjects, MembersAuthorizer,
    MembersCore, MembersEvent, MembersStores, MembershipCatalog,
};
use members_messaging::{
    CatalogueMembersListener, DisbandMembersOfDeletedProjectListener,
    FoundMembersOfStartedProjectListener, JoinByAcceptedInvitationListener,
    LetGoOfDeletedAccountListener, MemberCatalogRebuild, RememberPicturesListener,
    RememberTrashedProjectsListener, RememberWhoIsLeavingListener, RememberWhoSignedUpListener,
};
use outbox::Outbox;
use rebuilds_support::{InMemoryRebuildRuns, RebuildRuns, RebuildStores};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use wiring::snapshots::Snapshotted;
use wiring::{
    Assembled, Context, EventSourced, Feature, Messaging, Secrets, Snapshots, Storage, Unprepared,
    Wired,
};

pub const LIVE: &str = "broadcast-membership-changes";

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub accounts: AccountParts,
    pub events: Arc<dyn EventStore<MembersEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn MembershipCatalog>,
    pub projects: Arc<dyn KnownProjects>,
    pub tombstones: Arc<dyn Tombstones>,
    pub authorizer: Arc<dyn Authorizer>,
    pub inbox: Arc<dyn Inbox>,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its list and of its copy of the projects stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
}

pub fn core(ports: &Ports, context: &Context) -> MembersCore {
    MembersCore::new(
        MembersStores {
            store: ports.events.clone(),
            transactions: ports.transactions.clone(),
            catalog: ports.catalog.clone(),
            accounts: ports.accounts.clone(),
            projects: ports.projects.clone(),
            tombstones: ports.tombstones.clone(),
        },
        ports.authorizer.clone(),
        context.clock.clone(),
    )
}

pub struct AssembledMembers {
    pub assembled: Assembled,
    pub authorizer: Arc<dyn Authorizer>,
}

pub async fn assembled_members(
    storage: &Storage,
    clock: Arc<dyn Clock>,
    messaging: Messaging,
) -> Result<AssembledMembers, Unprepared> {
    let context = Context {
        with_accounts: true,
        clock,
        messaging,
        secrets: Secrets::drawn(),
    };
    let ports_kept = wiring::ports::<MembersFeature>(storage, &context).await?;
    let ports = ports_kept;
    let authorizer = ports.authorizer.clone();
    let wired = MembersFeature::wire(&ports, &context).await?;

    Ok(AssembledMembers {
        assembled: Assembled {
            named: MembersFeature::NAME,
            outbox: Some(ports.outbox.clone()),
            routes: wired.routes,
            topics: wired.topics,
            listeners: wired.listeners,
            settling: wired.settling,
            chores: wired.chores,
            chore_leases: ports.chore_leases.clone(),
        },
        authorizer,
    })
}

pub struct MembersFeature;

impl Feature for MembersFeature {
    const NAME: &'static str = "members";

    type Ports = Ports;

    async fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::in_memory(
            Self::NAME,
            members_store::codec(),
            members_messaging::message_for,
            context,
            snapshots,
        )?;
        let tombstones = InMemoryTombstones::new();
        let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
        let catalog = Arc::new(InMemoryMembershipCatalog::new());
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let inbox = Arc::new(InMemoryInbox::new(context.clock.clone()));
        let kept: [(&str, Arc<dyn Snapshotted>); 5] = [
            ("accounts", accounts.clone()),
            ("catalog", catalog.clone()),
            ("projects", projects.clone()),
            ("tombstones", Arc::new(tombstones.clone())),
            ("inbox", inbox.clone()),
        ];
        for (part, store) in kept {
            wiring::snapshots::join(snapshots, &format!("{}/{part}", Self::NAME), store)?;
        }
        let catalog: Arc<dyn MembershipCatalog> = catalog;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            events,
            transactions,
            accounts: AccountParts::of(accounts),
            catalog: catalog.clone(),
            projects: projects.clone(),
            tombstones: Arc::new(tombstones),
            authorizer: Arc::new(
                MembersAuthorizer::new(catalog, projects.clone(), projects)
                    .telling_through(context.access_changes_of(Self::NAME).await?),
            ),
            inbox,
            rebuilds: Arc::new(InMemoryRebuildRuns::new()),
            outbox,
        })
    }

    #[cfg(feature = "postgres")]
    async fn on_postgres(
        pool: sqlx::PgPool,
        context: &Context,
    ) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_postgres(
            &pool,
            members_store::codec(),
            members_messaging::message_for,
            context,
        );
        let accounts = AccountParts::of(Arc::new(accounts_support::PostgresAccountPeople::new(
            pool.clone(),
        )));
        let projects = Arc::new(projects_support::PostgresKnownProjects::new(pool.clone()));
        let catalog: Arc<dyn MembershipCatalog> = Arc::new(
            members_catalog::PostgresMembershipCatalog::new(pool.clone()),
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            transactions,
            accounts,
            catalog: catalog.clone(),
            projects: projects.clone(),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            authorizer: Arc::new(
                MembersAuthorizer::new(catalog, projects.clone(), projects)
                    .telling_through(context.access_changes_of(Self::NAME).await?),
            ),
            inbox: Arc::new(inbox::PostgresInbox::new(context.clock.clone())),
            rebuilds: Arc::new(rebuilds_support::PostgresRebuildRuns::new(pool.clone())),
            outbox,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            members_catalog::postgres::migrations(),
            accounts_support::postgres::migrations(),
            projects_support::postgres::migrations(),
            rebuilds_support::postgres::migrations(),
            tombstones::postgres::migrations(),
            inbox::postgres::migrations(),
        ]
    }

    #[cfg(feature = "sqlite")]
    async fn on_sqlite(
        pool: sqlx::SqlitePool,
        context: &Context,
    ) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_sqlite(
            &pool,
            members_store::codec(),
            members_messaging::message_for,
            context,
        );
        let accounts = AccountParts::of(Arc::new(accounts_support::SqliteAccountPeople::new(
            pool.clone(),
        )));
        let projects = Arc::new(projects_support::SqliteKnownProjects::new(pool.clone()));
        let catalog: Arc<dyn MembershipCatalog> =
            Arc::new(members_catalog::SqliteMembershipCatalog::new(pool.clone()));

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            transactions,
            accounts,
            catalog: catalog.clone(),
            projects: projects.clone(),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            authorizer: Arc::new(
                MembersAuthorizer::new(catalog, projects.clone(), projects)
                    .telling_through(context.access_changes_of(Self::NAME).await?),
            ),
            inbox: Arc::new(inbox::SqliteInbox::new(context.clock.clone())),
            rebuilds: Arc::new(rebuilds_support::SqliteRebuildRuns::new(pool.clone())),
            outbox,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            members_catalog::sqlite::migrations(),
            accounts_support::sqlite::migrations(),
            projects_support::sqlite::migrations(),
            rebuilds_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
            inbox::sqlite::migrations(),
        ]
    }

    fn chore_leases(ports: &Ports) -> Arc<dyn ChoreLeases> {
        ports.chore_leases.clone()
    }

    fn outbox(ports: &Ports) -> Option<Arc<dyn Outbox>> {
        Some(ports.outbox.clone())
    }

    async fn wire(ports: &Ports, context: &Context) -> Result<Wired, wiring::Unprepared> {
        let hearing = Hearing::new(ports.transactions.clone(), ports.inbox.clone());
        let broadcaster = Broadcaster::new();
        let members = core(ports, context);
        let project_trash = members_messaging::PROJECT_TRASH.rebuilt_with(
            Self::NAME,
            vec![Arc::new(MemberCatalogRebuild::new(members.clone()))],
            RebuildStores {
                runs: ports.rebuilds.clone(),
                transactions: ports.transactions.clone(),
                outbox: ports.outbox.clone(),
                clock: context.clock.clone(),
            },
        );

        let wired = Wired::serving(members_rest::router(members.clone()))
            .followed_live(vec![Arc::new(members_rest::MembersTopic::new(
                members.clone(),
                broadcaster.clone(),
            ))])
            .listening(vec![
                Arc::new(
                    hearing.inboxed(FoundMembersOfStartedProjectListener::new(members.clone())),
                ),
                Arc::new(hearing.inboxed(JoinByAcceptedInvitationListener::new(members.clone()))),
                Arc::new(hearing.inboxed(RememberWhoSignedUpListener::new(members.clone()))),
                Arc::new(hearing.inboxed(RememberWhoIsLeavingListener::new(members.clone()))),
                Arc::new(hearing.inboxed(RememberPicturesListener::new(members.clone()))),
                Arc::new(hearing.inboxed(LetGoOfDeletedAccountListener::new(members.clone()))),
                Arc::new(
                    hearing.inboxed(DisbandMembersOfDeletedProjectListener::new(members.clone())),
                ),
                Arc::new(hearing.inboxed(RememberTrashedProjectsListener::new(members.clone()))),
                Arc::new(hearing.inboxed(CatalogueMembersListener::new(members.clone()))),
                Arc::new(BroadcastChangesListener::new(
                    LIVE,
                    EVERY_MEMBERS,
                    broadcaster,
                    |_| vec![members_rest::MembershipChanges],
                )),
                Arc::new(project_trash.start),
                Arc::new(project_trash.finish),
            ])
            .doing_chores(vec![
                Arc::new(ForgetEndedStreams::of(
                    "forget-ended-members",
                    members.clone(),
                    |members: MembersCore, before, at_most| async move {
                        members.forget_ended_members(before, at_most).await
                    },
                    context.clock.clone(),
                )),
                Arc::new(hearing.forgetting("forget-old-member-hearings", context.clock.clone())),
                Arc::new(ForgetOldTombstones::of(
                    "forget-old-member-tombstones",
                    members,
                    |members: MembersCore, before, at_most| async move {
                        members.forget_tombstones_laid_before(before, at_most).await
                    },
                    context.clock.clone(),
                )),
                Arc::new(project_trash.chore),
            ]);

        Ok(wired)
    }
}

#[cfg(test)]
mod tests {

    use clock::SystemClock;
    use eventsourcing::{AccountId, Version};
    use members_core::{Member, ProjectLink, ProjectMembers, Role};
    use messaging::{InMemoryDeliveries, InProcessDispatcher};

    use super::*;

    pub(super) fn a_context() -> Context {
        Context {
            with_accounts: false,
            clock: Arc::new(SystemClock),
            messaging: Messaging::in_process(Arc::new(InProcessDispatcher::queueing_to(Arc::new(
                InMemoryDeliveries::new(),
            )))),
            secrets: Secrets::drawn(),
        }
    }

    pub(super) async fn the_list_keeps_what_it_is_told(ports: &Ports) {
        let ada = AccountId::from("account_ada");
        let project = ProjectLink::from("project_1");
        let mut transaction = ports
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");

        ports
            .catalog
            .remember(
                &mut transaction,
                &ProjectMembers {
                    project: project.clone(),
                    version: Version::of(1),
                    members: vec![Member {
                        account: ada.clone(),
                        role: Role::Owner,
                    }],
                },
            )
            .await
            .expect("the list's tables lie beside the events");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        assert_eq!(
            ports
                .catalog
                .role_of(None, &project, &ada)
                .await
                .expect("asking should succeed"),
            Some(Role::Owner)
        );
    }

    #[tokio::test]
    async fn the_feature_founds_the_members_of_a_started_project_lets_the_invited_join_remembers_who_signed_up_disbands_those_of_a_deleted_project_lists_every_change_tells_it_and_forgets_old_hearings()
     {
        // given: a context
        let context = a_context();

        // when: the feature is wired in memory
        let wired = MembersFeature::wire(
            &MembersFeature::in_memory(&context, None)
                .await
                .expect("the ports should be ready"),
            &context,
        )
        .await
        .expect("the feature should be wired");

        // then: it listens as it should, in that order
        let named: Vec<String> = wired
            .listeners
            .iter()
            .map(|listener| listener.named().as_str().to_owned())
            .collect();
        assert_eq!(
            named,
            [
                "found-members-of-started-project",
                "join-by-accepted-invitation",
                "remember-who-signed-up",
                "remember-who-is-leaving",
                "remember-pictures",
                "let-go-of-deleted-account",
                "disband-members-of-deleted-project",
                "members-remember-trashed-projects",
                "catalogue-members",
                "broadcast-membership-changes",
                "start-member-rebuilds",
                "finish-member-rebuilds"
            ]
        );
        // and: it forgets the members disbanded long ago, old hearings and old tombstones, and rebuilds its list and its copy of the trash
        assert_eq!(
            wired
                .chores
                .iter()
                .map(|chore| chore.named())
                .collect::<Vec<_>>(),
            [
                "forget-ended-members",
                "forget-old-member-hearings",
                "forget-old-member-tombstones",
                "rebuild-member-lists"
            ]
        );
    }
}

#[cfg(all(test, feature = "postgres"))]
mod postgres_tests {
    use email::EmailAddress;
    use eventsourcing::{AccountId, Agent};
    use members_core::Person;
    use test_harness::PostgresFixture;

    use super::*;

    #[tokio::test]
    async fn every_part_of_the_schema_lays_down_beside_the_others_again_and_holds_the_list() {
        // given: a database
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("members").await;

        // when: every part of the schema is laid down twice
        for _ in 0..2 {
            for schema in MembersFeature::postgres_schema() {
                schema
                    .run(&pool)
                    .await
                    .expect("each part keeps a ledger of its own, so none mistakes another's 0001");
            }
        }

        // then: the feature wired on it keeps what its list is told
        let ports = MembersFeature::on_postgres(pool.clone(), &super::tests::a_context())
            .await
            .expect("wiring should succeed");
        super::tests::the_list_keeps_what_it_is_told(&ports).await;
        // and: keeps it in the database
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM memberships")
            .fetch_one(&pool)
            .await
            .expect("counting should succeed");
        assert_eq!(
            kept, 1,
            "the list is kept in the feature's database, not in memory"
        );

        fixture.cleanup().await;
    }

    #[tokio::test]
    async fn founding_a_project_already_founded_leaves_the_transaction_it_shares_whole() {
        // given: the feature on a database
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("members").await;
        for schema in MembersFeature::postgres_schema() {
            schema.run(&pool).await.expect("the schema lays down");
        }
        let ports = MembersFeature::on_postgres(pool, &super::tests::a_context())
            .await
            .expect("wiring should succeed");
        let members = core(&ports, &super::tests::a_context());

        // when: a project is founded twice in one transaction
        let mut transaction = ports
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        for _ in 0..2 {
            members
                .found(Some(&mut transaction), "project_1", "account_ada")
                .await
                .expect("founding again is no failure");
        }
        let finished = transaction.finish().await;

        // then: the transaction commits
        assert!(finished.is_ok(), "{finished:?}");
        // and: the project has its owner
        assert_eq!(
            members
                .members("project_1", &Agent::System)
                .await
                .expect("a founded project has members")
                .state
                .len(),
            1,
            "a second founding that fails inside the transaction would take the first and everything beside it down with it"
        );

        fixture.cleanup().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_founding_that_loses_a_race_never_answers_success_over_a_lost_transaction() {
        // given: the feature on a database
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("members").await;
        for schema in MembersFeature::postgres_schema() {
            schema.run(&pool).await.expect("the schema lays down");
        }
        let ports = MembersFeature::on_postgres(pool, &super::tests::a_context())
            .await
            .expect("wiring should succeed");
        let members = core(&ports, &super::tests::a_context());
        // and: a project being founded in a transaction not yet committed
        let mut first = ports
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        members
            .found(Some(&mut first), "project_1", "account_ada")
            .await
            .expect("the first founding lands");

        // when: it is founded again in another transaction at the same time
        let racing = tokio::spawn({
            let (members, transactions) = (members.clone(), ports.transactions.clone());
            async move {
                let mut second = transactions
                    .begin()
                    .await
                    .expect("beginning should succeed");
                let founded = members
                    .found(Some(&mut second), "project_1", "account_ada")
                    .await;
                let beside = match &founded {
                    Ok(()) => Some(
                        members
                            .remember_person(
                                Some(&mut second),
                                &Person {
                                    account: AccountId::from("account_ada"),
                                    name: "Ada".to_owned(),
                                    email: EmailAddress::new("ada@example.com")
                                        .expect("the address is well formed"),
                                },
                            )
                            .await,
                    ),
                    Err(_) => None,
                };

                (founded, beside)
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        first.finish().await.expect("the first commits");
        let (founded, beside) = racing.await.expect("the second finishes");

        // then: the second either fails, to be tried again, or what is written beside it lands
        if founded.is_ok() {
            assert!(
                matches!(beside, Some(Ok(()))),
                "a founding answered as done over a transaction the database already gave up loses whatever is written beside it: {beside:?}"
            );
        }

        fixture.cleanup().await;
    }
}

#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests {
    use test_harness::SqliteFixture;

    use super::*;

    #[tokio::test]
    async fn every_part_of_the_schema_lays_down_beside_the_others_again_and_holds_the_list() {
        // given: a database
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("members").await;

        // when: every part of the schema is laid down twice
        for _ in 0..2 {
            for schema in MembersFeature::sqlite_schema() {
                schema
                    .run(&pool)
                    .await
                    .expect("each part keeps a ledger of its own, so none mistakes another's 0001");
            }
        }

        // then: the feature wired on it keeps what its list is told
        let ports = MembersFeature::on_sqlite(pool.clone(), &super::tests::a_context())
            .await
            .expect("wiring should succeed");
        super::tests::the_list_keeps_what_it_is_told(&ports).await;
        // and: keeps it in the database
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM memberships")
            .fetch_one(&pool)
            .await
            .expect("counting should succeed");
        assert_eq!(
            kept, 1,
            "the list is kept in the feature's database, not in memory"
        );

        fixture.cleanup().await;
    }
}
