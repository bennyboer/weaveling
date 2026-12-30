use std::sync::Arc;

use blocks_catalog::{InMemoryBlockCatalog, InMemoryKnownAccounts};
use blocks_core::{
    AddressLinkMailing, BlockCatalog, BlockEvent, BlockStores, BlocksCore, Guards, KnownAccounts,
    ProjectParts, Remembered,
};
use blocks_messaging::{
    BlockProjectsForAddressesListener, ForgetBlocksOfTheGoneListener,
    ForgetDeletedAccountsListener, RememberAccountAddressesListener, RememberProjectsListener,
};
use chores::{ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, ForgetEndedStreams};
use inbox::{Hearing, InMemoryInbox, Inbox};
use limits::{ForgetOldTries, InMemoryThrottles, RateLimiter, Throttles, TriesLimit};
use mailing::Mailer;
use outbox::Outbox;
use projects_support::InMemoryKnownProjects;
use rebuilds_support::{InMemoryRebuildRuns, Keeping, RebuildLists, RebuildRuns};
use registry::{InMemoryRegistry, Registry};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use wiring::snapshots::Snapshotted;
use wiring::{Assembled, Context, EventSourced, Feature, Snapshots, Storage, Unprepared, Wired};

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub events: Arc<dyn EventStore<BlockEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn BlockCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub projects: ProjectParts,
    pub accounts: Arc<dyn KnownAccounts>,
    pub registry: Arc<dyn Registry>,
    pub throttles: Arc<dyn Throttles>,
    pub mailing: Option<AddressLinkMailing>,
    /// How many links one address may ask for free, before each further ask waits.
    pub asking_address_links: TriesLimit,
    pub inbox: Arc<dyn Inbox>,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its copies stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
}

pub fn core(ports: &Ports, context: &Context) -> BlocksCore {
    let blocks = BlocksCore::new(
        BlockStores {
            store: ports.events.clone(),
            transactions: ports.transactions.clone(),
            registry: ports.registry.clone(),
            catalog: ports.catalog.clone(),
            tombstones: ports.tombstones.clone(),
        },
        Remembered {
            projects: ports.projects.clone(),
            accounts: ports.accounts.clone(),
        },
        Guards {
            throttles: ports.throttles.clone(),
            address_key: context.secrets.address_key.clone(),
        },
        context.clock.clone(),
    )
    .limiting_asking_address_links(ports.asking_address_links);
    match &ports.mailing {
        Some(mailing) => blocks.mailing_address_links(mailing.clone()),
        None => blocks,
    }
}

/// The blocks feature, assembled to mail links to what an address blocks through the instance's mailer,
/// leading to the address the instance is served at, if it knows it, and counted in its rate limit on mail to anyone.
pub async fn assembled_blocks(
    storage: &Storage,
    context: &Context,
    mailer: Arc<dyn Mailer>,
    links_to: Option<String>,
    mail_limiter: RateLimiter,
    asking_address_links: TriesLimit,
) -> Result<Assembled, Unprepared> {
    let ports_kept = wiring::ports::<BlockFeature>(storage, context).await?;
    let ports = Ports {
        mailing: links_to.map(|public_url| {
            AddressLinkMailing::through(mailer, &public_url).counted_in(mail_limiter)
        }),
        asking_address_links,
        ..ports_kept
    };
    let wired = BlockFeature::wire(&ports, context).await?;

    Ok(Assembled {
        named: BlockFeature::NAME,
        outbox: Some(ports.outbox.clone()),
        routes: wired.routes,
        topics: wired.topics,
        listeners: wired.listeners,
        settling: wired.settling,
        chores: wired.chores,
        chore_leases: ports.chore_leases.clone(),
    })
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = Hearing::new(ports.transactions.clone(), ports.inbox.clone());
    let blocks = core(ports, context);
    let remember_projects = hearing.inboxed(RememberProjectsListener::new(
        blocks.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let forget_deleted_accounts = hearing.inboxed(ForgetDeletedAccountsListener::new(
        blocks.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let block_for_addresses =
        hearing.inboxed(BlockProjectsForAddressesListener::new(blocks.clone()));
    let hand_address_blocks = hearing.inboxed(RememberAccountAddressesListener::new(
        blocks.clone(),
        context.secrets.address_key.clone(),
    ));
    let sweep = ForgetBlocksOfTheGoneListener::new(blocks.clone());

    let rebuild_lists = RebuildLists::of(
        "rebuild-blocks-lists",
        BlockFeature::NAME,
        Vec::new(),
        Keeping {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    )
    .copying(vec![Arc::new(blocks_messaging::PROJECT_NAMES)]);
    let start_rebuilds = rebuild_lists.on_request("start-blocks-rebuilds");
    let finish_rebuilds = rebuild_lists.on_restated("finish-blocks-rebuilds");

    Wired::serving(blocks_rest::router(blocks.clone()))
        .listening(vec![
            Arc::new(remember_projects),
            Arc::new(forget_deleted_accounts),
            Arc::new(block_for_addresses),
            Arc::new(hand_address_blocks),
            Arc::new(sweep),
            Arc::new(start_rebuilds),
            Arc::new(finish_rebuilds),
        ])
        .doing_chores(vec![
            Arc::new(ForgetOldTombstones::of(
                "forget-old-blocks-tombstones",
                blocks.clone(),
                |blocks: BlocksCore, before, at_most| async move {
                    blocks.forget_tombstones_laid_before(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(ForgetEndedStreams::of(
                "forget-ended-blocks",
                blocks.clone(),
                |blocks: BlocksCore, before, at_most| async move {
                    blocks.forget_ended_blocks(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(ForgetOldTries::new(
                "forget-old-blocks-tries",
                ports.throttles.clone(),
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-blocks-hearings", context.clock.clone())),
            Arc::new(rebuild_lists),
        ])
}

pub struct BlockFeature;

impl Feature for BlockFeature {
    const NAME: &'static str = "blocks";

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
            blocks_store::codec(),
            blocks_messaging::message_for,
            context,
            snapshots,
        )?;

        let tombstones = InMemoryTombstones::new();
        let catalog = Arc::new(InMemoryBlockCatalog::new());
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let accounts = Arc::new(InMemoryKnownAccounts::new(tombstones.clone()));
        let registry = Arc::new(InMemoryRegistry::new());
        let inbox = Arc::new(InMemoryInbox::new(context.clock.clone()));
        let kept: [(&str, Arc<dyn Snapshotted>); 6] = [
            ("catalog", catalog.clone()),
            ("projects", projects.clone()),
            ("accounts", accounts.clone()),
            ("tombstones", Arc::new(tombstones.clone())),
            ("registry", registry.clone()),
            ("inbox", inbox.clone()),
        ];
        for (part, store) in kept {
            wiring::snapshots::join(snapshots, &format!("{}/{part}", Self::NAME), store)?;
        }

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            events,
            transactions,
            catalog,
            projects: ProjectParts::of(projects),
            accounts,
            tombstones: Arc::new(tombstones),
            registry,
            throttles: Arc::new(InMemoryThrottles::default()),
            mailing: None,
            asking_address_links: blocks_core::ADDRESS_LINKS_ASKED,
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
            blocks_store::codec(),
            blocks_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(blocks_catalog::PostgresBlockCatalog::new(pool.clone())),
            projects: ProjectParts::of(Arc::new(projects_support::PostgresKnownProjects::new(
                pool.clone(),
            ))),
            accounts: Arc::new(blocks_catalog::PostgresKnownAccounts::new(pool.clone())),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            registry: Arc::new(registry::PostgresRegistry::new(pool.clone())),
            throttles: Arc::new(limits::PostgresThrottles::new(pool.clone())),
            mailing: None,
            asking_address_links: blocks_core::ADDRESS_LINKS_ASKED,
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
            blocks_catalog::postgres::migrations(),
            projects_support::postgres::migrations(),
            rebuilds_support::postgres::migrations(),
            tombstones::postgres::migrations(),
            registry::postgres::migrations(),
            inbox::postgres::migrations(),
            limits::postgres::migrations(),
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
            blocks_store::codec(),
            blocks_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(blocks_catalog::SqliteBlockCatalog::new(pool.clone())),
            projects: ProjectParts::of(Arc::new(projects_support::SqliteKnownProjects::new(
                pool.clone(),
            ))),
            accounts: Arc::new(blocks_catalog::SqliteKnownAccounts::new(pool.clone())),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            registry: Arc::new(registry::SqliteRegistry::new(pool.clone())),
            throttles: Arc::new(limits::SqliteThrottles::new(pool.clone())),
            mailing: None,
            asking_address_links: blocks_core::ADDRESS_LINKS_ASKED,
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
            blocks_catalog::sqlite::migrations(),
            projects_support::sqlite::migrations(),
            rebuilds_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
            registry::sqlite::migrations(),
            inbox::sqlite::migrations(),
            limits::sqlite::migrations(),
        ]
    }

    fn chore_leases(ports: &Ports) -> Arc<dyn ChoreLeases> {
        ports.chore_leases.clone()
    }

    fn outbox(ports: &Ports) -> Option<Arc<dyn Outbox>> {
        Some(ports.outbox.clone())
    }

    async fn wire(ports: &Ports, context: &Context) -> Result<Wired, wiring::Unprepared> {
        Ok(wire(ports, context))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use wiring::Messaging;

    use blocks_core::{BlockedFrom, BlockedSubject, Blocking, ProjectLink};
    use clock::FixedClock;
    use eventsourcing::{AccountId, Agent, Version};
    use messaging::{FakePublisher, InMemoryDeliveries, InProcessDispatcher};
    use projects_support::HearsProjects;
    use time::{Duration, OffsetDateTime};
    use tombstones::TOMBSTONES_KEPT_FOR;

    use wiring::Secrets;

    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    fn a_context() -> Context {
        Context {
            with_accounts: true,
            clock: Arc::new(FixedClock::new(
                NOW + TOMBSTONES_KEPT_FOR + Duration::SECOND,
            )),
            messaging: Messaging::in_process(Arc::new(InProcessDispatcher::queueing_to(Arc::new(
                InMemoryDeliveries::new(),
            )))),
            secrets: Secrets::drawn(),
        }
    }

    #[tokio::test]
    async fn the_feature_hears_projects_accounts_and_addresses_and_sweeps_blocks() {
        // given: the wired feature
        let context = a_context();
        let ports = BlockFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = BlockFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");

        // then: it listens to remember projects, to forget deleted accounts, to block projects for addresses,
        // to hand an address's blocks to its account, and to sweep
        let mut named: Vec<String> = wired
            .listeners
            .iter()
            .map(|listener| listener.named().as_str().to_owned())
            .collect();
        named.sort();
        assert_eq!(
            named,
            vec![
                "blocks-block-projects-for-addresses",
                "blocks-forget-deleted-accounts",
                "blocks-remember-account-addresses",
                "blocks-remember-projects",
                "finish-blocks-rebuilds",
                "forget-blocks-of-the-gone",
                "start-blocks-rebuilds",
            ]
        );
    }

    #[tokio::test]
    async fn the_feature_publishes_a_block_made_and_lifted() {
        // given: the wired feature knowing the loom, publishing what happens
        let published = Arc::new(FakePublisher::default());
        let context = Context {
            messaging: Messaging::in_process(published.clone()),
            ..a_context()
        };
        let ports = BlockFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let blocks = crate::core(&ports, &context);
        let the_loom = ProjectLink::from("project_loom");
        blocks
            .remember_project_name(None, the_loom.as_str(), "The Loom", Version::of(1))
            .await
            .expect("the loom is remembered");
        let ada = Agent::Account(AccountId::from("account_ada"));

        // when: ada blocks the loom from inviting her, then allows it again
        let Blocking::Made(block) = blocks
            .block(
                BlockedSubject::Project(the_loom),
                BlockedFrom::Inviting,
                &ada,
            )
            .await
            .expect("a known project is blocked")
        else {
            panic!("the block should have been made");
        };
        blocks
            .lift(&block.id.to_string(), &ada)
            .await
            .expect("her block is lifted");
        ports
            .outbox
            .deliver(10)
            .await
            .expect("delivering should succeed");

        // then: both went out, each on its key
        let keys: Vec<String> = published
            .heard()
            .iter()
            .map(|message| message.routing.to_string())
            .collect();
        assert_eq!(keys, [blocks_contract::BLOCKED, blocks_contract::LIFTED]);
    }

    #[tokio::test]
    async fn the_feature_forgets_its_old_tombstones_tries_and_hearings_as_chores() {
        // given: the wired feature with a deletion heard long ago and one heard a second later
        let clock = Arc::new(FixedClock::new(NOW));
        let context = Context {
            clock: clock.clone(),
            ..a_context()
        };
        let ports = BlockFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = BlockFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        for (project, heard) in [
            ("project_long_gone", NOW),
            ("project_just_gone", NOW + Duration::SECOND),
        ] {
            clock.set(heard);
            crate::core(&ports, &context)
                .forget_project(None, project, OffsetDateTime::UNIX_EPOCH)
                .await
                .expect("laying a tombstone should succeed");
        }
        // and: the time come when only the first is past keeping
        clock.set(NOW + TOMBSTONES_KEPT_FOR + Duration::SECOND);

        // when: its chores are taken
        let [chore, lifted, tries, hearings, rebuilding] = wired.chores.as_slice() else {
            panic!("the feature hands over five chores");
        };
        // and: one rebuilds its copy of the project names
        assert_eq!(rebuilding.named(), "rebuild-blocks-lists");
        // and: one forgets the blocks lifted or forgotten long ago
        assert_eq!(lifted.named(), "forget-ended-blocks");

        // then: one forgets old hearings, and one the old tries at asking for an address's link
        assert_eq!(hearings.named(), "forget-old-blocks-hearings");
        assert_eq!(tries.named(), "forget-old-blocks-tries");
        // and: one forgets the tombstones past keeping
        assert_eq!(chore.named(), "forget-old-blocks-tombstones");
        assert_eq!(
            chore
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            1,
            "only the long gone one's"
        );
    }
}
