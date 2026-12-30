mod retiring;

use std::sync::Arc;

use authorizing::{AllowingEverything, Authorizer};
use chores::{ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, ForgetEndedStreams};
use invitations_catalog::{InMemoryInvitationCatalog, InMemoryKnownBlocks, InMemoryTokenKeys};
use invitations_core::{
    AccountParts, Guards, INVITING_ALLOWED, InMemoryAccountPeople, InMemoryKnownProjects,
    InvitationCatalog, InvitationEvent, InvitationStores, InvitationsCore, KnownBlocks,
    ProjectParts, Remembered, TokenKeys,
};
use invitations_messaging::{
    AcceptTakenUpInvitationListener, CatalogueInvitationsListener, DeclineInvitationListener,
    ForgetDeletedAccountListener, RememberBlocksListener, RememberProjectNamesListener,
    RememberRolesListener, RememberStandingListener, RememberWhoSignedUpListener,
    WithdrawIfProjectGoneListener, WithdrawInvitationsOfDeletedProjectListener,
};
use invitations_rest::{InvitationsTopic, TellingInvitations, TellingProjects};
use limits::{ForgetOldTries, InMemoryThrottles, RateLimit, Throttles, TriesLimit};
use live::Broadcaster;
use outbox::Outbox;
use rebuilds_support::{InMemoryRebuildRuns, Keeping, RebuildLists, RebuildRuns};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use wiring::snapshots::Snapshotted;
use wiring::{
    Assembled, Context, EventSourced, Feature, Heard, Snapshots, Storage, Unprepared, Wired,
};

use crate::retiring::RetireDueInvitations;

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub events: Arc<dyn EventStore<InvitationEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub keys: Arc<dyn TokenKeys>,
    pub throttles: Arc<dyn Throttles>,
    pub catalog: Arc<dyn InvitationCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub blocks: Arc<dyn KnownBlocks>,
    pub accounts: AccountParts,
    pub projects: ProjectParts,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its copies stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
    pub links_to: Option<String>,
    pub inviting: RateLimit,
    /// How often one address may be invited free, before each further time waits.
    pub inviting_an_address: TriesLimit,
}

fn authorizer(ports: &Ports, context: &Context) -> Arc<dyn Authorizer> {
    if context.with_accounts {
        Arc::new(ports.heard.access.clone())
    } else {
        Arc::new(AllowingEverything)
    }
}

pub fn core(ports: &Ports, context: &Context) -> InvitationsCore {
    let invitations = InvitationsCore::new(
        InvitationStores {
            store: ports.events.clone(),
            transactions: ports.transactions.clone(),
            catalog: ports.catalog.clone(),
            keys: ports.keys.clone(),
            tombstones: ports.tombstones.clone(),
        },
        Remembered {
            blocks: ports.blocks.clone(),
            access: ports.heard.access.clone(),
            accounts: ports.accounts.clone(),
            projects: ports.projects.clone(),
        },
        Guards {
            authorizer: crate::authorizer(ports, context),
            throttles: ports.throttles.clone(),
        },
        context.clock.clone(),
    );

    crate::limited(invitations, ports)
}

fn limited(invitations: InvitationsCore, ports: &Ports) -> InvitationsCore {
    let invitations = invitations
        .limiting_invitations(ports.inviting)
        .limiting_inviting_an_address(ports.inviting_an_address);
    match &ports.links_to {
        Some(public_url) => invitations.linking_to(public_url),
        None => invitations,
    }
}

pub async fn assembled_invitations(
    storage: &Storage,
    context: &Context,
    links_to: Option<String>,
    inviting: RateLimit,
    inviting_an_address: TriesLimit,
) -> Result<Assembled, Unprepared> {
    let ports_kept = wiring::ports::<InvitationFeature>(storage, context).await?;
    let ports = Ports {
        links_to,
        inviting,
        inviting_an_address,
        ..ports_kept
    };
    let wired = InvitationFeature::wire(&ports, context).await?;

    Ok(Assembled {
        named: InvitationFeature::NAME,
        outbox: Some(ports.outbox.clone()),
        routes: wired.routes,
        topics: wired.topics,
        listeners: wired.listeners,
        settling: wired.settling,
        chores: wired.chores,
        chore_leases: ports.chore_leases.clone(),
    })
}

pub struct InvitationFeature;

impl Feature for InvitationFeature {
    const NAME: &'static str = "invitations";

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
            invitations_store::codec(),
            invitations_messaging::message_for,
            context,
            snapshots,
        )?;

        let tombstones = InMemoryTombstones::new();
        let keys = Arc::new(InMemoryTokenKeys::new());
        let catalog = Arc::new(InMemoryInvitationCatalog::new(tombstones.clone()));
        let blocks = Arc::new(InMemoryKnownBlocks::new(tombstones.clone()));
        let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let kept: [(&str, Arc<dyn Snapshotted>); 6] = [
            ("keys", keys.clone()),
            ("catalog", catalog.clone()),
            ("blocks", blocks.clone()),
            ("accounts", accounts.clone()),
            ("projects", projects.clone()),
            ("tombstones", Arc::new(tombstones.clone())),
        ];
        for (part, store) in kept {
            wiring::snapshots::join(snapshots, &format!("{}/{part}", Self::NAME), store)?;
        }

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            events,
            transactions,
            keys,
            throttles: Arc::new(InMemoryThrottles::default()),
            catalog,
            blocks,
            accounts: AccountParts::of(accounts),
            projects: ProjectParts::of(projects),
            tombstones: Arc::new(tombstones),
            heard: Heard::in_memory(Self::NAME, context, snapshots).await?,
            links_to: None,
            inviting: INVITING_ALLOWED,
            inviting_an_address: invitations_core::INVITING_AN_ADDRESS,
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
            invitations_store::codec(),
            invitations_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            transactions,
            keys: Arc::new(invitations_catalog::PostgresTokenKeys::new(pool.clone())),
            throttles: Arc::new(limits::PostgresThrottles::new(pool.clone())),
            catalog: Arc::new(invitations_catalog::PostgresInvitationCatalog::new(
                pool.clone(),
            )),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            blocks: Arc::new(invitations_catalog::PostgresKnownBlocks::new(pool.clone())),
            accounts: AccountParts::of(Arc::new(accounts_support::PostgresAccountPeople::new(
                pool.clone(),
            ))),
            projects: ProjectParts::of(Arc::new(projects_support::PostgresKnownProjects::new(
                pool.clone(),
            ))),
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
            links_to: None,
            inviting: INVITING_ALLOWED,
            inviting_an_address: invitations_core::INVITING_AN_ADDRESS,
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
            limits::postgres::migrations(),
            invitations_catalog::postgres::migrations(),
            tombstones::postgres::migrations(),
            accounts_support::postgres::migrations(),
            blocks_support::postgres::migrations(),
            projects_support::postgres::migrations(),
            rebuilds_support::postgres::migrations(),
        ]
        .into_iter()
        .chain(Heard::postgres_migrations())
        .collect()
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
            invitations_store::codec(),
            invitations_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            transactions,
            keys: Arc::new(invitations_catalog::SqliteTokenKeys::new(pool.clone())),
            throttles: Arc::new(limits::SqliteThrottles::new(pool.clone())),
            catalog: Arc::new(invitations_catalog::SqliteInvitationCatalog::new(
                pool.clone(),
            )),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            blocks: Arc::new(invitations_catalog::SqliteKnownBlocks::new(pool.clone())),
            accounts: AccountParts::of(Arc::new(accounts_support::SqliteAccountPeople::new(
                pool.clone(),
            ))),
            projects: ProjectParts::of(Arc::new(projects_support::SqliteKnownProjects::new(
                pool.clone(),
            ))),
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
            links_to: None,
            inviting: INVITING_ALLOWED,
            inviting_an_address: invitations_core::INVITING_AN_ADDRESS,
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
            limits::sqlite::migrations(),
            invitations_catalog::sqlite::migrations(),
            tombstones::sqlite::migrations(),
            accounts_support::sqlite::migrations(),
            blocks_support::sqlite::migrations(),
            projects_support::sqlite::migrations(),
            rebuilds_support::sqlite::migrations(),
        ]
        .into_iter()
        .chain(Heard::sqlite_migrations())
        .collect()
    }

    fn chore_leases(ports: &Ports) -> Arc<dyn ChoreLeases> {
        ports.chore_leases.clone()
    }

    fn outbox(ports: &Ports) -> Option<Arc<dyn Outbox>> {
        Some(ports.outbox.clone())
    }

    async fn wire(ports: &Ports, context: &Context) -> Result<Wired, wiring::Unprepared> {
        let hearing = ports.heard.hearing(ports.transactions.clone());
        let broadcaster = Broadcaster::new();
        let telling = Arc::new(TellingInvitations::around(
            ports.catalog.clone(),
            context
                .teller(broadcaster.clone(), messaging::Topic::named("invitations"))
                .await?,
        ));
        let invitations = InvitationsCore::new(
            InvitationStores {
                store: ports.events.clone(),
                transactions: ports.transactions.clone(),
                catalog: telling.clone(),
                keys: ports.keys.clone(),
                tombstones: ports.tombstones.clone(),
            },
            Remembered {
                blocks: ports.blocks.clone(),
                access: ports.heard.access.clone(),
                accounts: ports.accounts.clone(),
                projects: ProjectParts::of(Arc::new(TellingProjects::around(
                    ports.projects.clone(),
                    telling,
                ))),
            },
            Guards {
                authorizer: crate::authorizer(ports, context),
                throttles: ports.throttles.clone(),
            },
            context.clock.clone(),
        );
        let invitations = crate::limited(invitations, ports);

        let rebuild_lists = RebuildLists::of(
            "rebuild-invitation-lists",
            Self::NAME,
            Vec::new(),
            Keeping {
                runs: ports.rebuilds.clone(),
                transactions: ports.transactions.clone(),
                outbox: ports.outbox.clone(),
                clock: context.clock.clone(),
            },
        )
        .copying(vec![Arc::new(invitations_messaging::PROJECT_NAMES)]);
        let start_rebuilds = rebuild_lists.on_request("start-invitation-rebuilds");
        let finish_rebuilds = rebuild_lists.on_restated("finish-invitation-rebuilds");

        let wired = Wired::serving(invitations_rest::router(invitations.clone()))
            .followed_live(vec![Arc::new(InvitationsTopic::new(
                invitations.clone(),
                broadcaster,
            ))])
            .listening(vec![
                Arc::new(
                    hearing.inboxed(AcceptTakenUpInvitationListener::new(invitations.clone())),
                ),
                Arc::new(hearing.inboxed(DeclineInvitationListener::new(invitations.clone()))),
                Arc::new(hearing.inboxed(CatalogueInvitationsListener::new(
                    invitations.clone(),
                    ports.outbox.clone(),
                    context.clock.clone(),
                ))),
                Arc::new(hearing.inboxed(WithdrawIfProjectGoneListener::new(invitations.clone()))),
                Arc::new(hearing.inboxed(RememberWhoSignedUpListener::new(invitations.clone()))),
                Arc::new(hearing.inboxed(ForgetDeletedAccountListener::new(invitations.clone()))),
                Arc::new(hearing.inboxed(RememberProjectNamesListener::new(
                    invitations.clone(),
                    ports.outbox.clone(),
                    context.clock.clone(),
                ))),
                Arc::new(WithdrawInvitationsOfDeletedProjectListener::new(
                    invitations.clone(),
                )),
                Arc::new(hearing.inboxed(RememberRolesListener::new(invitations.clone()))),
                Arc::new(hearing.inboxed(RememberStandingListener::new(invitations.clone()))),
                Arc::new(hearing.inboxed(RememberBlocksListener::new(invitations.clone()))),
                Arc::new(start_rebuilds),
                Arc::new(finish_rebuilds),
            ])
            .doing_chores(vec![
                Arc::new(ForgetEndedStreams::of(
                    "forget-ended-invitations",
                    invitations.clone(),
                    |invitations: InvitationsCore, before, at_most| async move {
                        invitations.forget_ended_invitations(before, at_most).await
                    },
                    context.clock.clone(),
                )),
                Arc::new(RetireDueInvitations::new(invitations.clone())),
                Arc::new(ForgetOldTombstones::of(
                    "forget-old-invitation-tombstones",
                    invitations.clone(),
                    |invitations: InvitationsCore, before, at_most| async move {
                        invitations
                            .forget_tombstones_laid_before(before, at_most)
                            .await
                    },
                    context.clock.clone(),
                )),
                Arc::new(
                    hearing.forgetting("forget-old-invitation-hearings", context.clock.clone()),
                ),
                Arc::new(ForgetOldTries::new(
                    "forget-old-invitation-tries",
                    ports.throttles.clone(),
                    context.clock.clone(),
                )),
                Arc::new(rebuild_lists),
            ]);

        Ok(wired)
    }
}

#[cfg(test)]
mod tests {
    use acting::Acting;
    use wiring::Messaging;

    use clock::{Clock, FixedClock, SystemClock};
    use email::EmailAddress;
    use eventsourcing::Version;
    use eventsourcing::{Agent, AggregateId};
    use invitations_core::{
        HearsProjects, InvitationId, InvitationSummary, InvitationTokenDigest, KIND, Outcome, Scope,
    };
    use messaging::{InMemoryDeliveries, InProcessDispatcher};
    use time::OffsetDateTime;

    use wiring::Secrets;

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
        let summary = InvitationSummary {
            id: InvitationId::generate(OffsetDateTime::UNIX_EPOCH),
            version: Version::of(1),
            to: EmailAddress::new("ada@example.com").expect("a plain address"),
            digest: InvitationTokenDigest::kept("ab12".to_owned()),
            issued_by: None,
            issued_at: OffsetDateTime::UNIX_EPOCH,
            until: OffsetDateTime::UNIX_EPOCH,
            outcome: Outcome::Open,
            retire_after: OffsetDateTime::UNIX_EPOCH,
            scope: Scope::Instance,
            for_account: None,
        };

        let mut transaction = ports
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        ports
            .catalog
            .remember(&mut transaction, &summary)
            .await
            .expect("the list's table lies beside the events");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        assert_eq!(
            ports
                .catalog
                .listed_after(None, 10)
                .await
                .expect("listing should succeed"),
            vec![summary]
        );
    }

    #[tokio::test]
    async fn the_feature_forgets_its_old_tombstones_as_a_chore() {
        // given: the feature wired with a tombstone laid long ago
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let context = Context {
            clock: clock.clone(),
            ..a_context()
        };
        let ports = InvitationFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = InvitationFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        core(&ports, &context)
            .forget_project(None, "project_long_gone", OffsetDateTime::UNIX_EPOCH)
            .await
            .expect("laying a tombstone should succeed");
        // and: the time come when it is past keeping
        clock.set(SystemClock.now());

        // then: among its chores is one forgetting old tombstones
        let chore = wired
            .chores
            .iter()
            .find(|chore| chore.named() == "forget-old-invitation-tombstones")
            .expect("the feature forgets its tombstones as a chore");

        // and: it forgets the tombstone
        assert_eq!(
            chore
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            1
        );
    }

    #[tokio::test]
    async fn the_feature_retires_forgets_its_tombstones_and_forgets_old_hearings_as_chores() {
        // given: what the feature is wired with
        let context = a_context();

        // when: it is wired
        let wired = InvitationFeature::wire(
            &InvitationFeature::in_memory(&context, None)
                .await
                .expect("the ports should be ready"),
            &context,
        )
        .await
        .expect("the feature should be wired");

        // then: its chores forget the invitations retired long ago, retire, forget its tombstones, forget old hearings and tries, and rebuild its copies
        assert_eq!(
            wired
                .chores
                .iter()
                .map(|chore| chore.named())
                .collect::<Vec<_>>(),
            [
                "forget-ended-invitations",
                "retire-due-invitations",
                "forget-old-invitation-tombstones",
                "forget-old-invitation-hearings",
                "forget-old-invitation-tries",
                "rebuild-invitation-lists"
            ]
        );
    }

    #[tokio::test]
    async fn the_feature_retires_what_is_due_as_a_chore() {
        // given: the feature wired with an invitation due for retiring
        let context = a_context();
        let ports = InvitationFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = InvitationFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        let issued = core(&ports, &context)
            .invite_to_instance(
                &Acting {
                    agent: Agent::Account("account_grace".into()),
                    operator: true,
                },
                "ada@example.com",
            )
            .await
            .expect("an operator may invite");
        let mut transaction = ports
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        ports
            .catalog
            .remember(
                &mut transaction,
                &InvitationSummary {
                    retire_after: OffsetDateTime::UNIX_EPOCH,
                    ..issued.clone()
                },
            )
            .await
            .expect("remembering should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        // then: among its chores is one retiring what is due
        let chore = wired
            .chores
            .iter()
            .find(|chore| chore.named() == "retire-due-invitations")
            .expect("the feature retires as a chore");
        // and: it retires the invitation
        assert_eq!(
            chore
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            1
        );
        // and: in the system's name
        let told = ports
            .events
            .read_from(None, &AggregateId::from(&issued.id), KIND, Version::of(1))
            .await
            .expect("reading should succeed");
        assert!(matches!(
            told.last().map(|recorded| &recorded.event),
            Some(InvitationEvent::Snapshotted { retired: true, .. })
        ));
        assert_eq!(
            told.last().map(|recorded| &recorded.metadata.agent),
            Some(&Agent::System),
            "retiring is the system keeping the list tidy, nobody's act"
        );
    }

    #[tokio::test]
    async fn the_feature_mails_and_hears_its_invitations_taken_up_declined_and_listed_who_signed_up_and_the_projects_names()
     {
        // given: what the feature is wired with
        let context = a_context();

        // when: it is wired
        let wired = InvitationFeature::wire(
            &InvitationFeature::in_memory(&context, None)
                .await
                .expect("the ports should be ready"),
            &context,
        )
        .await
        .expect("the feature should be wired");

        // then: it hears its invitations issued, taken up, declined and listed, who signed up, the projects' names
        // and the blocks
        for named in [
            "accept-taken-up-invitation",
            "decline-invitation",
            "catalogue-invitation",
            "withdraw-invitation-if-project-gone",
            "invitations-remember-who-signed-up",
            "invitations-forget-deleted-account",
            "remember-project-names",
            "withdraw-invitations-of-deleted-project",
            "invitations-remember-roles",
            "invitations-remember-standing",
            "invitations-remember-blocks",
            "start-invitation-rebuilds",
            "finish-invitation-rebuilds",
        ] {
            assert!(
                wired
                    .listeners
                    .iter()
                    .any(|listener| listener.named().as_str() == named),
                "{named}"
            );
        }
    }
}

#[cfg(all(test, feature = "postgres"))]
mod postgres_tests {
    use test_harness::PostgresFixture;

    use super::*;

    #[tokio::test]
    async fn every_part_of_the_schema_lays_down_beside_the_others_again_and_holds_the_list() {
        // given: a database of its own
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("invitations").await;

        // when: every part of the schema is laid down twice
        for _ in 0..2 {
            for schema in InvitationFeature::postgres_schema() {
                schema
                    .run(&pool)
                    .await
                    .expect("each part keeps a ledger of its own, so none mistakes another's 0001");
            }
        }

        // then: the list keeps what it is told
        let ports = InvitationFeature::on_postgres(pool.clone(), &super::tests::a_context())
            .await
            .expect("wiring should succeed");
        super::tests::the_list_keeps_what_it_is_told(&ports).await;
        // and: in the database
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM invitation_summaries")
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

#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests {
    use test_harness::SqliteFixture;

    use super::*;

    #[tokio::test]
    async fn every_part_of_the_schema_lays_down_beside_the_others_again_and_holds_the_list() {
        // given: a database of its own
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("invitations").await;

        // when: every part of the schema is laid down twice
        for _ in 0..2 {
            for schema in InvitationFeature::sqlite_schema() {
                schema
                    .run(&pool)
                    .await
                    .expect("each part keeps a ledger of its own, so none mistakes another's 0001");
            }
        }

        // then: the list keeps what it is told
        let ports = InvitationFeature::on_sqlite(pool.clone(), &super::tests::a_context())
            .await
            .expect("wiring should succeed");
        super::tests::the_list_keeps_what_it_is_told(&ports).await;
        // and: in the database
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM invitation_summaries")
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
