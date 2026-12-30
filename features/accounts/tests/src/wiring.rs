use std::sync::Arc;

use accounts_catalog::InMemoryAccountCatalog;
use accounts_core::{
    Account, AccountError, AccountEvent, AccountId, AccountStores, AccountsCore, Dismissal,
    EmailAddress, EmailAddresses, InMemoryKnownProjects, InMemoryTombstones, InvitationTicket,
    InvitationTickets, Operators, ProjectParts, SecretStores, SecretsError, Session, Sessions,
    TokenDigest,
};
use accounts_secrets::InMemorySecrets;
use accounts_wiring::Ports;
use async_trait::async_trait;
use axum::Router;
use chores::{Chore, InMemoryChoreLeases};
use clock::FixedClock;
use eventsourcing::{
    AggregateId, EventSourcingService, EventStore, FailsAppending, InMemoryEventStore,
    RefusesAppending, ServiceError, Standing,
};
use inbox::InMemoryInbox;
use limits::InMemoryThrottles;
use mailing::{FakeMailbox, Mail, Mailer, Unsent};
use messaging::{DeliveryConsumer, InMemoryDeliveries, InProcessDispatcher};
use outbox::{InMemoryOutbox, Outbox};
use time::OffsetDateTime;
use transactions::{InMemoryTransactions, Transaction, Transactions};
use trash_keeping::InMemoryTrash;
use wiring::{Context, Messaging, Secrets};

pub const ADA: &str = "ada@example.com";
pub const HER_PASSWORD: &str = "correct horse battery";

pub struct Wired {
    pub accounts: AccountsCore,
    pub routes: Router,
    pub store: Arc<InMemoryEventStore<AccountEvent>>,
    pub secrets: Arc<InMemorySecrets>,
    pub throttles: Arc<InMemoryThrottles>,
    pub told: Arc<InMemoryOutbox>,
    pub mailbox: Arc<FakeMailbox>,
    pub clock: Arc<FixedClock>,
    pub catalog: Arc<InMemoryAccountCatalog>,
    pub trash: Arc<InMemoryTrash>,
    pub projects: Arc<InMemoryKnownProjects>,
    pub tombstones: InMemoryTombstones,
    pub chores: Vec<Arc<dyn Chore>>,
    pub consuming: DeliveryConsumer,
    pub publisher: Arc<InProcessDispatcher>,
}

impl Wired {
    pub async fn account(
        &self,
        id: &AccountId,
    ) -> Result<Standing<Account>, ServiceError<AccountError>> {
        EventSourcingService::new(self.store.clone(), self.clock.clone())
            .latest(None, &AggregateId::from(id))
            .await
    }
}

pub fn a_workbench() -> Wired {
    let clock = Arc::new(FixedClock::new(clock::at(1_700_000_000)));
    let deliveries = Arc::new(InMemoryDeliveries::new());
    let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
    let told = Arc::new(InMemoryOutbox::new(dispatcher.clone(), clock.clone()));
    let store = Arc::new(InMemoryEventStore::enqueuing_to(
        told.clone(),
        accounts_messaging::message_for,
    ));
    let secrets = Arc::new(InMemorySecrets::default());
    let throttles = Arc::new(InMemoryThrottles::default());
    let mailbox = Arc::new(FakeMailbox::default());
    let catalog = Arc::new(InMemoryAccountCatalog::new());
    let trash = Arc::new(InMemoryTrash::new());
    let tombstones = InMemoryTombstones::new();
    let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let ports = Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        events: store.clone(),
        transactions: Arc::new(InMemoryTransactions::new()),
        secrets: SecretStores::kept_by(secrets.clone(), throttles.clone()),
        catalog: catalog.clone(),
        trash: trash.clone(),
        projects: ProjectParts::of(projects.clone()),
        tombstones: Arc::new(tombstones.clone()),
        inbox: Arc::new(InMemoryInbox::new(clock.clone())),
        mailer: mailbox.clone(),
        outbox: told.clone(),
        rebuilds: Arc::new(rebuilds_support::InMemoryRebuildRuns::new()),
    };
    let context = Context {
        with_accounts: false,
        clock: clock.clone(),
        messaging: Messaging::in_process(dispatcher.clone()),
        secrets: Secrets::drawn(),
    };
    let wired = accounts_wiring::wire(&ports, &context);
    for listener in &wired.listeners {
        dispatcher.listen(listener.clone());
    }

    let accounts = accounts_wiring::core(&ports, &context);

    Wired {
        accounts: accounts.clone(),
        routes: accounts_rest::recognising(accounts, wired.routes),
        store,
        secrets,
        throttles,
        told,
        mailbox,
        consuming: DeliveryConsumer::new(dispatcher.clone(), deliveries, clock.clone()),
        publisher: dispatcher,
        clock,
        catalog,
        trash,
        projects,
        tombstones,
        chores: wired.chores,
    }
}

impl Wired {
    pub fn refusing_appends(&self) -> AccountsCore {
        self.over(Arc::new(RefusesAppending(self.store.clone())))
    }

    pub fn refusing_to_open_sessions(&self) -> AccountsCore {
        AccountsCore::new(
            AccountStores {
                store: self.store.clone(),
                transactions: Arc::new(InMemoryTransactions::new()),
                secrets: SecretStores {
                    sessions: Arc::new(RefusesOpening(self.secrets.clone())),
                    ..SecretStores::kept_by(self.secrets.clone(), self.throttles.clone())
                },
                catalog: self.catalog.clone(),
                trash: self.trash.clone(),
                projects: ProjectParts::of(self.projects.clone()),
                tombstones: Arc::new(self.tombstones.clone()),
            },
            self.mailbox.clone(),
            self.clock.clone(),
        )
    }

    pub fn failing_to_mail(&self) -> AccountsCore {
        AccountsCore::new(
            AccountStores {
                store: self.store.clone(),
                transactions: Arc::new(InMemoryTransactions::new()),
                secrets: SecretStores::kept_by(self.secrets.clone(), self.throttles.clone()),
                catalog: self.catalog.clone(),
                trash: self.trash.clone(),
                projects: ProjectParts::of(self.projects.clone()),
                tombstones: Arc::new(self.tombstones.clone()),
            },
            Arc::new(RefusesMailing),
            self.clock.clone(),
        )
    }

    pub fn losing_races(&self, times: u8) -> AccountsCore {
        self.over(Arc::new(FailsAppending::losing_races(
            self.store.clone(),
            times,
        )))
    }

    fn over(&self, store: Arc<dyn EventStore<AccountEvent>>) -> AccountsCore {
        AccountsCore::new(
            AccountStores {
                store,
                transactions: Arc::new(InMemoryTransactions::new()),
                secrets: SecretStores::kept_by(self.secrets.clone(), self.throttles.clone()),
                catalog: self.catalog.clone(),
                trash: self.trash.clone(),
                projects: ProjectParts::of(self.projects.clone()),
                tombstones: Arc::new(self.tombstones.clone()),
            },
            self.mailbox.clone(),
            self.clock.clone(),
        )
    }

    pub async fn claim(
        &self,
        email: &EmailAddress,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        let mut transaction = begun().await;
        self.secrets
            .claim(&mut transaction, email, account, at)
            .await?;
        finished(transaction).await;

        Ok(())
    }

    pub async fn keep_ticket(
        &self,
        digest: &TokenDigest,
        ticket: &InvitationTicket,
    ) -> Result<bool, SecretsError> {
        let mut transaction = begun().await;
        let kept = self
            .secrets
            .keep_ticket(&mut transaction, digest, ticket)
            .await?;
        finished(transaction).await;

        Ok(kept)
    }

    pub async fn take_ticket(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<InvitationTicket>, SecretsError> {
        let mut transaction = begun().await;
        let taken = self.secrets.take_ticket(&mut transaction, digest).await?;
        finished(transaction).await;

        Ok(taken)
    }

    pub async fn dismiss(&self, account: &AccountId) -> Result<Dismissal, SecretsError> {
        let mut transaction = begun().await;
        let dismissal = self.secrets.dismiss(&mut transaction, account).await?;
        finished(transaction).await;

        Ok(dismissal)
    }

    pub async fn open(&self, digest: &TokenDigest, session: &Session) -> Result<(), SecretsError> {
        let mut transaction = begun().await;
        self.secrets.open(&mut transaction, digest, session).await?;
        finished(transaction).await;

        Ok(())
    }

    pub async fn forget_ticket(&self, invitation: &str) -> Result<(), SecretsError> {
        let mut transaction = begun().await;
        self.secrets
            .forget_ticket(&mut transaction, invitation)
            .await?;
        finished(transaction).await;

        Ok(())
    }

    pub async fn settle(&self) {
        loop {
            let published = self
                .told
                .deliver(128)
                .await
                .expect("delivering should succeed")
                .published;
            let taken = self.consuming.drain(128).await;

            if published == 0 && taken == 0 {
                break;
            }
        }
    }

    pub fn codes_sent_to(&self, address: &str) -> Vec<String> {
        self.mailbox
            .sent_to(address)
            .iter()
            .filter_map(|mail| {
                mail.body
                    .split_whitespace()
                    .find(|word| {
                        word.len() == 6 && word.bytes().all(|digit| digit.is_ascii_digit())
                    })
                    .map(str::to_owned)
            })
            .collect()
    }

    pub fn last_code_sent_to(&self, address: &str) -> String {
        self.codes_sent_to(address)
            .pop()
            .expect("a code should have been sent")
    }
}

async fn begun() -> Transaction {
    InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed")
}

async fn finished(transaction: Transaction) {
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

struct RefusesMailing;

#[async_trait]
impl Mailer for RefusesMailing {
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        Err(Unsent {
            to: mail.to,
            because: "the mail server cannot be reached".to_owned(),
        })
    }
}

struct RefusesOpening(Arc<InMemorySecrets>);

#[async_trait]
impl Sessions for RefusesOpening {
    async fn open(
        &self,
        _transaction: &mut Transaction,
        _digest: &TokenDigest,
        _session: &Session,
    ) -> Result<(), SecretsError> {
        Err(SecretsError::Backend(
            "the sessions cannot be reached".into(),
        ))
    }

    async fn find(&self, digest: &TokenDigest) -> Result<Option<Session>, SecretsError> {
        self.0.find(digest).await
    }

    async fn extend(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        until: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        self.0.extend(transaction, digest, until).await
    }

    async fn end(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<(), SecretsError> {
        self.0.end(transaction, digest).await
    }
    async fn end_every_session_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        self.0.end_every_session_of(transaction, account).await
    }

    async fn keep_newest_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        owing: bool,
        keep: usize,
    ) -> Result<(), SecretsError> {
        self.0
            .keep_newest_of(transaction, account, owing, keep)
            .await
    }

    async fn forget_sessions_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        self.0.forget_sessions_run_out_before(before, at_most).await
    }
}

/// The accounts' routes over the core given, each call recognised as an account signed in where it holds one's session.
pub fn served(accounts: AccountsCore) -> Router {
    accounts_rest::recognising(accounts.clone(), accounts_rest::router(accounts))
}
