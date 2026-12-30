mod forgetting;

use std::sync::Arc;

use crate::forgetting::ForgetRunOutSessionsAndCodes;
use accounts_catalog::InMemoryAccountCatalog;
use accounts_core::{
    AccountCatalog, AccountEvent, AccountStores, AccountTries, AccountsCore, InMemoryKnownProjects,
    InMemoryTombstones, KeyCeremonies, ProjectParts, SecretStores, SigningUp, Tombstones, TotpKey,
};
use accounts_messaging::{
    AccountCatalogRebuild, CatalogueAccountsListener, KeepInvitationTicketsListener,
    RememberProjectMembersListener, RememberTrashedProjectsListener,
};
use accounts_secrets::InMemorySecrets;
use admission::Routes;
use chores::{Chore, ChoreLeases, InMemoryChoreLeases};
use eventsourcing::EventStore;
use inbox::{Hearing, InMemoryInbox, Inbox};
use limits::{ForgetOldTries, InMemoryThrottles, RateLimit};
use mailing::{LoggingMailer, Mailer};
use messaging::Listener;
use outbox::Outbox;
use projects_support::RebuiltCopy;
use rebuilds_support::{InMemoryRebuildRuns, RebuildRuns, RebuildStores};
use tombstones::ForgetOldTombstones;
use transactions::Transactions;
use trash_keeping::{InMemoryTrash, PurgeTheTrash, Trash};
use wiring::{Context, EventSourced, Feature, Snapshots, Storage, Unprepared, Wired};

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub events: Arc<dyn EventStore<AccountEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub secrets: SecretStores,
    pub catalog: Arc<dyn AccountCatalog>,
    pub trash: Arc<dyn Trash>,
    pub projects: ProjectParts,
    pub tombstones: Arc<dyn Tombstones>,
    pub inbox: Arc<dyn Inbox>,
    pub mailer: Arc<dyn Mailer>,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its list and of its copy of the projects stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
}

pub fn core(ports: &Ports, context: &Context) -> AccountsCore {
    AccountsCore::new(
        AccountStores {
            store: ports.events.clone(),
            transactions: ports.transactions.clone(),
            secrets: ports.secrets.clone(),
            catalog: ports.catalog.clone(),
            trash: ports.trash.clone(),
            projects: ports.projects.clone(),
            tombstones: ports.tombstones.clone(),
        },
        ports.mailer.clone(),
        context.clock.clone(),
    )
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    Wired::serving(accounts_rest::router(core(ports, context)))
        .listening(listeners(ports, context))
        .doing_chores(chores(ports, context))
}

/// The rebuilds of the list of accounts and of the accounts' copy of which projects are in the trash.
fn project_trash(ports: &Ports, context: &Context) -> RebuiltCopy {
    accounts_messaging::PROJECT_TRASH.rebuilt_with(
        AccountFeature::NAME,
        vec![Arc::new(AccountCatalogRebuild::new(core(ports, context)))],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    )
}

fn listeners(ports: &Ports, context: &Context) -> Vec<Arc<dyn Listener>> {
    let hearing = Hearing::new(ports.transactions.clone(), ports.inbox.clone());
    vec![
        Arc::new(hearing.inboxed(CatalogueAccountsListener::new(core(ports, context)))),
        Arc::new(hearing.inboxed(KeepInvitationTicketsListener::new(core(ports, context)))),
        Arc::new(hearing.inboxed(RememberTrashedProjectsListener::new(core(ports, context)))),
        Arc::new(hearing.inboxed(RememberProjectMembersListener::new(core(ports, context)))),
        Arc::new(crate::project_trash(ports, context).start),
        Arc::new(crate::project_trash(ports, context).finish),
    ]
}

fn chores(ports: &Ports, context: &Context) -> Vec<Arc<dyn Chore>> {
    let hearing = Hearing::new(ports.transactions.clone(), ports.inbox.clone());
    vec![
        Arc::new(hearing.forgetting("forget-old-account-hearings", context.clock.clone())),
        Arc::new(ForgetOldTries::new(
            "forget-old-account-tries",
            ports.secrets.throttles.clone(),
            context.clock.clone(),
        )),
        Arc::new(ForgetOldTombstones::of(
            "forget-old-account-tombstones",
            core(ports, context),
            |accounts: AccountsCore, before, at_most| async move {
                accounts
                    .forget_tombstones_laid_before(before, at_most)
                    .await
            },
            context.clock.clone(),
        )),
        Arc::new(ForgetRunOutSessionsAndCodes::new(
            core(ports, context),
            context.clock.clone(),
        )),
        Arc::new(PurgeTheTrash::new(
            "sweep-deleted-accounts",
            ports.trash.clone(),
            Arc::new(core(ports, context)),
            context.clock.clone(),
        )),
        Arc::new(crate::project_trash(ports, context).chore),
    ]
}

pub struct AssembledAccounts {
    /// The accounts' routes, each admitting whom it says.
    pub routes: Routes,
    pub core: AccountsCore,
    pub outbox: Arc<dyn Outbox>,
    pub listeners: Vec<Arc<dyn Listener>>,
    pub chores: Vec<Arc<dyn Chore>>,
    /// The leases the accounts' chores take, kept in their own database.
    pub chore_leases: Arc<dyn ChoreLeases>,
}

pub async fn assembled_accounts(
    storage: &Storage,
    context: &Context,
    mailer: Arc<dyn Mailer>,
) -> Result<AssembledAccounts, Unprepared> {
    let ports_kept = wiring::ports::<AccountFeature>(storage, context).await?;
    let ports = Ports {
        mailer,
        ..ports_kept
    };

    Ok(AssembledAccounts::serving(
        core(&ports, context),
        ports.outbox.clone(),
        listeners(&ports, context),
        chores(&ports, context),
        ports.chore_leases.clone(),
    ))
}

impl AssembledAccounts {
    fn serving(
        core: AccountsCore,
        outbox: Arc<dyn Outbox>,
        listeners: Vec<Arc<dyn Listener>>,
        chores: Vec<Arc<dyn Chore>>,
        chore_leases: Arc<dyn ChoreLeases>,
    ) -> Self {
        Self {
            routes: accounts_rest::router(core.clone()),
            core,
            outbox,
            listeners,
            chores,
            chore_leases,
        }
    }

    pub fn signing_up(self, signing_up: SigningUp) -> Self {
        Self::serving(
            self.core.signing_up(signing_up),
            self.outbox,
            self.listeners,
            self.chores,
            self.chore_leases,
        )
    }

    pub fn limiting_tries(self, tries: AccountTries) -> Self {
        Self::serving(
            self.core.limiting_tries(tries),
            self.outbox,
            self.listeners,
            self.chores,
            self.chore_leases,
        )
    }

    pub fn limiting_mail(self, allowed: RateLimit) -> Self {
        Self::serving(
            self.core.limiting_mail(allowed),
            self.outbox,
            self.listeners,
            self.chores,
            self.chore_leases,
        )
    }

    pub fn sealing_totp_secrets(self, key: TotpKey) -> Self {
        Self::serving(
            self.core.sealing_totp_secrets(key),
            self.outbox,
            self.listeners,
            self.chores,
            self.chore_leases,
        )
    }

    pub fn holding_key_ceremonies(self, ceremonies: KeyCeremonies) -> Self {
        Self::serving(
            self.core.holding_key_ceremonies(ceremonies),
            self.outbox,
            self.listeners,
            self.chores,
            self.chore_leases,
        )
    }
}

pub struct AccountFeature;

impl Feature for AccountFeature {
    const NAME: &'static str = "accounts";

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
            accounts_store::codec(),
            accounts_messaging::message_for,
            context,
            snapshots,
        )?;
        let secrets = Arc::new(InMemorySecrets::default());
        let catalog = Arc::new(InMemoryAccountCatalog::new());
        let trash = Arc::new(InMemoryTrash::new());
        let tombstones = InMemoryTombstones::new();
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let inbox = Arc::new(InMemoryInbox::new(context.clock.clone()));
        let part = |store: &str| format!("{}/{store}", Self::NAME);
        wiring::snapshots::join(snapshots, &part("secrets"), secrets.clone())?;
        wiring::snapshots::join(snapshots, &part("catalog"), catalog.clone())?;
        wiring::snapshots::join(snapshots, &part("trash"), trash.clone())?;
        wiring::snapshots::join(snapshots, &part("projects"), projects.clone())?;
        wiring::snapshots::join(snapshots, &part("tombstones"), Arc::new(tombstones.clone()))?;
        wiring::snapshots::join(snapshots, &part("inbox"), inbox.clone())?;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            events,
            transactions,
            secrets: SecretStores::kept_by(secrets, Arc::new(InMemoryThrottles::default())),
            catalog,
            trash,
            projects: ProjectParts::of(projects),
            tombstones: Arc::new(tombstones),
            inbox,
            mailer: Arc::new(LoggingMailer),
            rebuilds: Arc::new(InMemoryRebuildRuns::new()),
            outbox,
        })
    }

    #[cfg(feature = "postgres")]
    async fn on_postgres(pool: sqlx::PgPool, context: &Context) -> Result<Ports, Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_postgres(
            &pool,
            accounts_store::codec(),
            accounts_messaging::message_for,
            context,
        );
        let secrets = Arc::new(accounts_secrets::PostgresSecrets::new(pool.clone()));
        let throttles = Arc::new(limits::PostgresThrottles::new(pool.clone()));

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            transactions,
            secrets: SecretStores::kept_by(secrets, throttles),
            catalog: Arc::new(accounts_catalog::PostgresAccountCatalog::new(pool.clone())),
            projects: ProjectParts::of(Arc::new(projects_support::PostgresKnownProjects::new(
                pool.clone(),
            ))),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            trash: Arc::new(trash_keeping::PostgresTrash::new(pool.clone())),
            inbox: Arc::new(inbox::PostgresInbox::new(context.clock.clone())),
            mailer: Arc::new(LoggingMailer),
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
            accounts_secrets::postgres::migrations(),
            accounts_catalog::postgres::migrations(),
            limits::postgres::migrations(),
            inbox::postgres::migrations(),
            trash_keeping::postgres::migrations(),
            projects_support::postgres::migrations(),
            rebuilds_support::postgres::migrations(),
            tombstones::postgres::migrations(),
        ]
    }

    #[cfg(feature = "sqlite")]
    async fn on_sqlite(pool: sqlx::SqlitePool, context: &Context) -> Result<Ports, Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_sqlite(
            &pool,
            accounts_store::codec(),
            accounts_messaging::message_for,
            context,
        );
        let secrets = Arc::new(accounts_secrets::SqliteSecrets::new(pool.clone()));
        let throttles = Arc::new(limits::SqliteThrottles::new(pool.clone()));

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            transactions,
            secrets: SecretStores::kept_by(secrets, throttles),
            catalog: Arc::new(accounts_catalog::SqliteAccountCatalog::new(pool.clone())),
            projects: ProjectParts::of(Arc::new(projects_support::SqliteKnownProjects::new(
                pool.clone(),
            ))),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            trash: Arc::new(trash_keeping::SqliteTrash::new(pool.clone())),
            inbox: Arc::new(inbox::SqliteInbox::new(context.clock.clone())),
            mailer: Arc::new(LoggingMailer),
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
            accounts_secrets::sqlite::migrations(),
            accounts_catalog::sqlite::migrations(),
            limits::sqlite::migrations(),
            inbox::sqlite::migrations(),
            trash_keeping::sqlite::migrations(),
            projects_support::sqlite::migrations(),
            rebuilds_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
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
