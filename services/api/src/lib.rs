mod accounts;
mod backend;
mod client;
mod compressing;
mod flaky;
mod its_own;
mod mail;
mod messages;
mod plain_http;
mod relays;
mod settings;
mod shielding;
mod sign_up;

use std::sync::Arc;

use accounts_contract::{AccountsModeDTO, ServiceModeDTO};
use accounts_core::{AccountsCore, AccountsError, KeyCeremonies, OperatorCode, TotpKey};
use accounts_wiring::AssembledAccounts;
use admitting::Caller::Anyone;
use admitting::{Recognised, Routes};
use appearances_wiring::AppearanceFeature;
use assets_wiring::Keeping;
use authorizing::{AllowingEverything, Authorizer};
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use axum::{middleware, routing};
use boards_wiring::BoardFeature;
use chores::InMemoryChoreLeases;
use clock::Clock;
use eventsourcing::Agent;
use feedback_wiring::FeedbackFeature;
use guests_wiring::RecognisingGuests;
use ideas_wiring::IdeaFeature;
use jetstream::FillingAlarm;
use live::Topics;
use mailing::{LoggingMailer, Mailer};
use messaging::{
    ConcurrencyLimit, Deliveries, InMemoryDeliveries, InProcessDispatcher, Listener, Publisher,
};
use outline_wiring::OutlineFeature;
use projects_wiring::ProjectFeature;
use readings_wiring::ReadingsFeature;
use refusals_wiring::RefusalFeature;
use scenes_wiring::SceneFeature;
use statistics_wiring::StatisticsFeature;
use tower_http::trace::TraceLayer;
use wiring::{Assembled, Context, Messaging};

use crate::flaky::FlakyListener;

pub use accounts::{Accounts, UnreadableAccounts, WEAVELING_ACCOUNTS};
pub use backend::{Backend, Unchosen, WEAVELING_DATA, WEAVELING_DATABASE_URL};
pub use chores::{Chore, ChoreLeases, Chores, LeasedChores};
pub use client::{ServedClient, serving_the_client};
pub use flaky::{Flakiness, Unflaky, WEAVELING_FLAKY};
pub use its_own::answering_only_its_own;
pub use mail::{Mailing, Unmailable, WEAVELING_MAIL_DROP, WEAVELING_MAIL_LOG};
pub use messages::{Consumers, Consuming, Messages, NatsConsuming};
pub use plain_http::signing_in_over_plain_http;
pub use relays::Relays;
pub use settings::{
    AssetSettings, MailCaps, POOL_PER_FEATURE, Sending, Setting, Settings, Through, Transport,
    UnfitSize, Unlistenable, UnreadableAssets, UnreadableConsumers, UnreadableHosts,
    UnreadableMailCap, UnreadablePasskeySealingKey, UnreadablePool, UnreadablePublicUrl,
    UnreadableSending, UnreadableShare, UnreadableTotpKey, UnreadableTransport, UnsetSecrets,
    Unsettled, WEAVELING_ADDRESS_KEY, WEAVELING_ADDRESS_KEY_FILE, WEAVELING_ASSETS_FOLDER,
    WEAVELING_ASSETS_MOST_EACH_ACCOUNT, WEAVELING_ASSETS_MOST_EACH_PROJECT,
    WEAVELING_ASSETS_MOST_EACH_UPLOAD, WEAVELING_ASSETS_MOST_KEPT, WEAVELING_CLIENT_DIR,
    WEAVELING_CONFIG, WEAVELING_CONSUMERS_FOR_EACH_LISTENER, WEAVELING_HOSTS, WEAVELING_LISTEN,
    WEAVELING_LISTENERS_SHARE_OF_POOL, WEAVELING_MAIL_ANYONE_EACH_HOUR, WEAVELING_MAIL_FROM,
    WEAVELING_MAIL_INVITATIONS_EACH_HOUR, WEAVELING_MAIL_RESEND_KEY,
    WEAVELING_MAIL_RESEND_KEY_FILE, WEAVELING_MAIL_SMTP_HOST, WEAVELING_MAIL_SMTP_PASSWORD,
    WEAVELING_MAIL_SMTP_PASSWORD_FILE, WEAVELING_MAIL_SMTP_PORT, WEAVELING_MAIL_SMTP_SECURITY,
    WEAVELING_MAIL_SMTP_USER, WEAVELING_MESSAGES_HANDLED_AT_ONCE, WEAVELING_NATS_MAX_BYTES,
    WEAVELING_NATS_ROOT, WEAVELING_NATS_URL, WEAVELING_PASSKEY_SEALING_KEY,
    WEAVELING_PASSKEY_SEALING_KEY_FILE, WEAVELING_POOL_PER_FEATURE, WEAVELING_PUBLIC_URL,
    WEAVELING_TOTP_KEY, WEAVELING_TOTP_KEY_FILE, WEAVELING_TRANSPORT,
};
pub use shielding::shielded;
pub use sign_up::{SignUp, UnreadableSignUp, WEAVELING_SIGN_UP};
pub use wiring::{Secrets, Settling, Storage, Unprepared};

#[cfg(any(feature = "postgres", feature = "sqlite"))]
const MESSAGING: &str = "messaging";

pub struct Adapters {
    clock: Arc<dyn Clock>,
    dispatcher: Arc<InProcessDispatcher>,
    deliveries: Arc<dyn Deliveries>,
    messages: Messages,
    /// The leases of the chores that belong to the messaging, kept in its own database.
    messaging_leases: Arc<dyn ChoreLeases>,
    features: Vec<Assembled>,
    accounts: Option<AssembledAccounts>,
    recognising_guests: Option<RecognisingGuests>,
    authorizer: Arc<dyn Authorizer>,
    flakiness: Option<Flakiness>,
    pool_each_feature: Option<u32>,
    listeners_share_of_pool: u8,
    sign_up: SignUp,
}

impl Adapters {
    pub async fn assembled(
        storage: Storage,
        accounts: Accounts,
        mailer: Arc<dyn Mailer>,
        links_to: Option<String>,
        caps: MailCaps,
        secrets: Secrets,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, Unprepared> {
        Self::keeping_assets(
            storage,
            Messages::InTheDatabase,
            accounts,
            mailer,
            links_to,
            caps,
            AssetSettings::default().keeping(accounts),
            secrets,
            clock,
        )
        .await
    }

    /// Assembled like `assembled`, but with the asset limits the operator chose,
    /// and the messages travelling where the operator chose.
    #[allow(clippy::too_many_arguments)]
    pub async fn keeping_assets(
        storage: Storage,
        messages: Messages,
        accounts: Accounts,
        mailer: Arc<dyn Mailer>,
        links_to: Option<String>,
        caps: MailCaps,
        assets: Keeping,
        secrets: Secrets,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, Unprepared> {
        let MessagingDatabase {
            deliveries,
            leases: messaging_leases,
        } = messaging_database(&storage, &messages).await?;
        let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
        let publisher: Arc<dyn Publisher> = match &messages {
            Messages::InTheDatabase => dispatcher.clone(),
            Messages::OverNats(jetstream) => Arc::new(jetstream.publisher()),
        };
        let messaging = Messaging {
            publisher,
            broadcasting: messages.broadcasting(),
        };
        let members = match accounts {
            Accounts::On => Some(
                members_wiring::assembled_members(&storage, clock.clone(), messaging.clone())
                    .await?,
            ),
            Accounts::Off => None,
        };
        let authorizer: Arc<dyn Authorizer> = match &members {
            Some(members) => members.authorizer.clone(),
            None => Arc::new(AllowingEverything),
        };
        let with_accounts = accounts == Accounts::On;
        let context = Context {
            with_accounts,
            clock: clock.clone(),
            messaging,
            secrets,
        };

        let mut features = vec![
            wiring::assemble::<ProjectFeature>(&storage, &context).await?,
            wiring::assemble::<SceneFeature>(&storage, &context).await?,
            wiring::assemble::<IdeaFeature>(&storage, &context).await?,
            wiring::assemble::<BoardFeature>(&storage, &context).await?,
            wiring::assemble::<OutlineFeature>(&storage, &context).await?,
            wiring::assemble::<AppearanceFeature>(&storage, &context).await?,
            wiring::assemble::<StatisticsFeature>(&storage, &context).await?,
            wiring::assemble::<ReadingsFeature>(&storage, &context).await?,
            wiring::assemble::<FeedbackFeature>(&storage, &context).await?,
            wiring::assemble::<RefusalFeature>(&storage, &context).await?,
            assets_wiring::assembled_assets(&storage, &context, assets).await?,
        ];
        if let Some(members) = members {
            features.push(members.assembled);
        }
        let (accounts, recognising_guests) = match accounts {
            Accounts::On => {
                let accounts =
                    accounts_wiring::assembled_accounts(&storage, &context, mailer.clone())
                        .await?
                        .capping_mail(caps.anyone_each_hour);
                features.push(
                    invitations_wiring::assembled_invitations(
                        &storage,
                        &context,
                        links_to.clone(),
                        caps.invitations_each_hour,
                    )
                    .await?,
                );
                features.push(
                    notifications_wiring::assembled_notifications(
                        &storage,
                        &context,
                        mailer.clone(),
                        links_to.clone(),
                        accounts.core.mail_cap(),
                    )
                    .await?,
                );
                let guests = guests_wiring::assembled_guests(
                    &storage,
                    &context,
                    mailer.clone(),
                    links_to.clone(),
                    caps.guest_links_each_hour,
                )
                .await?;
                features.push(guests.assembled);
                features.push(
                    blocks_wiring::assembled_blocks(
                        &storage,
                        &context,
                        mailer,
                        links_to,
                        accounts.core.mail_cap(),
                    )
                    .await?,
                );
                (Some(accounts), Some(guests.recognising))
            }
            Accounts::Off => (None, None),
        };

        Ok(Self {
            clock,
            dispatcher,
            deliveries,
            messages,
            messaging_leases,
            features,
            accounts,
            recognising_guests,
            authorizer,
            flakiness: None,
            pool_each_feature: storage.pool_each_feature(),
            listeners_share_of_pool: messaging::LISTENERS_SHARE_OF_POOL,
            sign_up: SignUp::Open,
        })
    }

    pub async fn in_memory(accounts: Accounts, clock: Arc<dyn Clock>) -> Self {
        Self::assembled(
            Storage::InMemory,
            accounts,
            Arc::new(LoggingMailer),
            None,
            MailCaps::default(),
            Secrets::drawn(),
            clock,
        )
        .await
        .expect("nothing kept in memory needs preparing")
    }

    pub fn authorizer(&self) -> Arc<dyn Authorizer> {
        self.authorizer.clone()
    }

    pub async fn draw_operator_code(&self) -> Result<Option<OperatorCode>, AccountsError> {
        match &self.accounts {
            Some(accounts) => accounts.core.draw_operator_code().await,
            None => Ok(None),
        }
    }

    pub fn signing_up(self, sign_up: SignUp) -> Self {
        Self {
            sign_up,
            accounts: self
                .accounts
                .map(|accounts| accounts.signing_up(sign_up.into())),
            ..self
        }
    }

    pub fn sealing_totp_secrets(self, key: TotpKey) -> Self {
        Self {
            accounts: self
                .accounts
                .map(|accounts| accounts.sealing_totp_secrets(key)),
            ..self
        }
    }

    pub fn holding_key_ceremonies(self, ceremonies: KeyCeremonies) -> Self {
        Self {
            accounts: self
                .accounts
                .map(|accounts| accounts.holding_key_ceremonies(ceremonies)),
            ..self
        }
    }

    /// Lets each feature's listeners use the given percentage of its pool,
    /// leaving the rest to requests and whatever else reads or writes.
    pub fn sharing_the_pool_with_listeners(self, percent: u8) -> Self {
        Self {
            listeners_share_of_pool: percent,
            ..self
        }
    }

    pub fn refusing_on_purpose(self, flakiness: Flakiness) -> Self {
        Self {
            flakiness: Some(flakiness),
            ..self
        }
    }

    /// How the listeners take their messages, from where they travel.
    /// On NATS, the listeners are those `app` registers, so `Consuming::ready` waits until after it.
    pub fn consuming_messages(&self) -> Consuming {
        match &self.messages {
            Messages::InTheDatabase => Consuming::FromTheDatabase(self.consuming()),
            Messages::OverNats(jetstream) => Consuming::FromNats(Box::new(NatsConsuming {
                jetstream: jetstream.as_ref().clone(),
                registered: self.dispatcher.clone(),
                clock: self.clock.clone(),
                consumers_for_each_listener: messaging::CONSUMERS_FOR_EACH_LISTENER,
                handled_at_once: messaging::HANDLED_AT_ONCE,
                ack_wait: jetstream::ACK_WAIT,
            })),
        }
    }

    /// The consumer of the deliveries in the database.
    pub fn consuming(&self) -> messaging::DeliveryConsumer {
        messaging::DeliveryConsumer::new(
            self.dispatcher.clone(),
            self.deliveries.clone(),
            self.clock.clone(),
        )
    }

    /// Every feature's chores with the leases kept in its database,
    /// and on NATS the chore that watches how full the stream is, with the messaging's leases.
    pub fn chores(&self) -> Vec<LeasedChores> {
        let messaging: Vec<Arc<dyn Chore>> = match &self.messages {
            Messages::InTheDatabase => Vec::new(),
            Messages::OverNats(jetstream) => vec![Arc::new(FillingAlarm::new(
                (**jetstream).clone(),
                self.messaging_leases.clone(),
                self.clock.clone(),
            ))],
        };

        self.features
            .iter()
            .map(Assembled::leased_chores)
            .chain(self.accounts.iter().map(|accounts| LeasedChores {
                leases: accounts.chore_leases.clone(),
                chores: accounts.chores.clone(),
            }))
            .chain([LeasedChores {
                leases: self.messaging_leases.clone(),
                chores: messaging,
            }])
            .collect()
    }

    pub fn settling(&self) -> Vec<Arc<dyn Settling>> {
        self.features
            .iter()
            .flat_map(|feature| feature.settling.clone())
            .collect()
    }

    pub fn outboxes(&self) -> Vec<Arc<dyn outbox::Outbox>> {
        self.features
            .iter()
            .filter_map(|feature| feature.outbox.clone())
            .chain(self.accounts.iter().map(|accounts| accounts.outbox.clone()))
            .collect()
    }
}

/// What the messaging keeps in a database of its own.
struct MessagingDatabase {
    /// The deliveries, kept there only with the messages in the database, in memory on NATS where none are queued.
    deliveries: Arc<dyn Deliveries>,
    leases: Arc<dyn ChoreLeases>,
}

async fn messaging_database(
    storage: &Storage,
    messages: &Messages,
) -> Result<MessagingDatabase, Unprepared> {
    let in_the_database = matches!(messages, Messages::InTheDatabase);
    match storage {
        Storage::InMemory => Ok(MessagingDatabase {
            deliveries: Arc::new(InMemoryDeliveries::new()),
            leases: Arc::new(InMemoryChoreLeases::new()),
        }),
        #[cfg(feature = "postgres")]
        Storage::Postgres(databases) => {
            let pool = databases.ready(MESSAGING).await?;
            wiring::postgres::lay_out(MESSAGING, &pool, chores::postgres::migrations()).await?;
            let deliveries: Arc<dyn Deliveries> = if in_the_database {
                wiring::postgres::lay_out(MESSAGING, &pool, messaging::postgres::migrations())
                    .await?;
                Arc::new(messaging::PostgresDeliveries::new(pool.clone()))
            } else {
                Arc::new(InMemoryDeliveries::new())
            };

            Ok(MessagingDatabase {
                deliveries,
                leases: Arc::new(chores::PostgresChoreLeases::new(pool)),
            })
        }
        #[cfg(feature = "sqlite")]
        Storage::Sqlite(files) => {
            let pool = files.ready(MESSAGING).await?;
            wiring::sqlite::lay_out(MESSAGING, &pool, chores::sqlite::migrations()).await?;
            let deliveries: Arc<dyn Deliveries> = if in_the_database {
                wiring::sqlite::lay_out(MESSAGING, &pool, messaging::sqlite::migrations()).await?;
                Arc::new(messaging::SqliteDeliveries::new(pool.clone()))
            } else {
                Arc::new(InMemoryDeliveries::new())
            };

            Ok(MessagingDatabase {
                deliveries,
                leases: Arc::new(chores::SqliteChoreLeases::new(pool)),
            })
        }
    }
}

pub fn app(adapters: Adapters) -> Router {
    let told = ServiceModeDTO {
        accounts: adapters.accounts.as_ref().map(|accounts| AccountsModeDTO {
            sign_up: adapters.sign_up.told().to_owned(),
            can_set_up_totp: accounts.core.keeps_totp(),
            can_add_keys: accounts.core.keeps_keys(),
        }),
    };
    let service = Routes::new()
        .route("/health", routing::get(health), &[Anyone])
        .route("/mode", routing::get(move || mode(told.clone())), &[Anyone]);
    let mut routes = Routes::new().nest("/service", service);

    let limiting_concurrency = |listeners: Vec<Arc<dyn Listener>>| match adapters.pool_each_feature
    {
        Some(pooled) => {
            let limit = ConcurrencyLimit::share_of(pooled, adapters.listeners_share_of_pool);
            listeners
                .into_iter()
                .map(|listener| limit.applied_to(listener))
                .collect()
        }
        None => listeners,
    };
    let accounts_listeners: Vec<Arc<dyn Listener>> = adapters
        .accounts
        .iter()
        .flat_map(|accounts| limiting_concurrency(accounts.listeners.clone()))
        .collect();
    let mut listeners = Vec::new();
    let mut topics: Vec<Arc<dyn live::Topic>> = Vec::new();
    for feature in adapters.features {
        routes = routes.merge(feature.routes);
        topics.extend(feature.topics);
        listeners.extend(limiting_concurrency(feature.listeners));
    }
    for listener in listeners.into_iter().chain(accounts_listeners) {
        adapters.dispatcher.listen(match adapters.flakiness {
            Some(flakiness) => FlakyListener::wrapping(listener, flakiness),
            None => listener,
        });
    }

    let routes = routes.merge(live::live_socket(Topics::of(topics)));

    let recognising = Recognising {
        accounts: adapters
            .accounts
            .as_ref()
            .map(|accounts| accounts.core.clone()),
        guests: adapters.recognising_guests,
    };
    let routes = match adapters.accounts {
        Some(accounts) => routes.merge(accounts.routes),
        None => routes,
    };
    let api = routes.served().layer(middleware::from_fn_with_state(
        recognising,
        recognising_callers,
    ));

    Router::new()
        .nest(
            "/api",
            api.fallback(no_such_route)
                .layer(crate::compressing::answers()),
        )
        .layer(TraceLayer::new_for_http())
}

/// What recognises who calls: the accounts, if the instance runs with them, and the guests.
#[derive(Clone)]
struct Recognising {
    accounts: Option<AccountsCore>,
    guests: Option<RecognisingGuests>,
}

/// Recognises who calls, once, before routing, and refuses nobody: an account signed in before a guest,
/// each acting as themselves; without accounts, everyone acts locally. Each route then admits whom it says.
async fn recognising_callers(
    State(recognising): State<Recognising>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(accounts) = &recognising.accounts else {
        admitting::recognise(&mut request, Recognised::SignedIn, Agent::Local);
        return next.run(request).await;
    };
    let recognised = match accounts_rest::recognised(accounts, &mut request).await {
        Ok(false) => match &recognising.guests {
            Some(guests) => guests.recognised(&mut request).await,
            None => Ok(false),
        },
        told => told,
    };

    match recognised {
        Ok(_) => next.run(request).await,
        Err(problem) => problem.into_response(),
    }
}

async fn no_such_route() -> StatusCode {
    StatusCode::NOT_FOUND
}

async fn health() -> &'static str {
    "ok"
}

async fn mode(told: ServiceModeDTO) -> Json<ServiceModeDTO> {
    Json(told)
}

#[cfg(test)]
mod flaky_tests;
#[cfg(test)]
mod given_up_tests;
#[cfg(test)]
mod worded_tests;
