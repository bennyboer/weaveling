mod accounts;
mod asset_settings;
mod carried;
mod compressing;
mod each_ip_address;
mod flaky;
mod instance_limits;
mod mail_limit;
mod readiness;
mod relays;
mod setting;
mod sign_up;

use admission::{RouteOptions, TimeLimit};
use limits::RateLimit;
use std::sync::Arc;

use accounts_contract::{AccountsModeDTO, ServiceModeDTO};
use accounts_core::{AccountsCore, AccountsError, KeyCeremonies, OperatorCode, TotpKey};
use accounts_wiring::AssembledAccounts;
use admission::Caller::Anyone;
use admission::{Recognised, Routes};
use appearances_wiring::AppearanceFeature;
use assets_wiring::Keeping;
use authorizing::{AllowingEverything, Authorizer};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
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
use live::Topics;
use mailing::{LoggingMailer, Mailer};
use messaging::{
    ConcurrencyLimit, CountedListener, Deliveries, InMemoryDeliveries, InProcessDispatcher,
    Listener, Publisher, TimeLimitedListener,
};
use outline_wiring::OutlineFeature;
use projects_wiring::ProjectFeature;
use readings_wiring::ReadingsFeature;
use rebuilds_wiring::RebuildFeature;
use refusals_wiring::RefusalFeature;
use scenes_wiring::SceneFeature;
use statistics_wiring::StatisticsFeature;
use trash_wiring::TrashFeature;
use wiring::{Assembled, Context, Messaging};

use crate::flaky::FlakyListener;

pub use accounts::{Accounts, UnreadableAccounts, WEAVELING_ACCOUNTS};
pub use asset_settings::AssetSettings;
pub use carried::{Carried, Carrier};
pub use chores::{Chore, ChoreLeases, Chores, LeasedChores};
pub use flaky::{Flakiness, Unflaky, WEAVELING_FLAKY};
pub use instance_limits::{
    EACH_IP_ADDRESS_ALLOWED, InstanceLimits, InstanceTries, LARGEST_REQUEST,
};
pub use live::ServedBuild;
pub use mail_limit::{CODES, GUEST_LINKS, MAIL_MOST, MAIL_PER, MAIL_SHARES, MailLimit, NOTICES};
pub use readiness::{DatabaseNeeded, Needed};
pub use relays::{NamedOutbox, Relays};
pub use setting::Setting;
pub use sign_up::{SignUp, UnreadableSignUp, WEAVELING_SIGN_UP};
pub use wiring::{Secrets, Settling, Snapshots, Storage, Unprepared};

#[cfg(any(feature = "postgres", feature = "sqlite"))]
const MESSAGING: &str = "messaging";

/// Where notices are counted against their share of the mail limit, apart from the codes.
const MAILING_NOTICES: &str = "mailing-notices";

/// Where mail of no share is counted against what is left of the mail limit.
const MAILING_THE_REST: &str = "mailing-the-rest";

pub struct Adapters {
    clock: Arc<dyn Clock>,
    dispatcher: Arc<InProcessDispatcher>,
    deliveries: Arc<dyn Deliveries>,
    carried: Carried,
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
    served_build: Option<ServedBuild>,
    largest_request: usize,
    each_ip_address: RateLimit,
    /// What the instance cannot work without, asked whenever someone asks whether it is ready.
    needed: Vec<Arc<dyn Needed>>,
}

impl Adapters {
    pub async fn assembled(
        storage: Storage,
        accounts: Accounts,
        mailer: Arc<dyn Mailer>,
        links_to: Option<String>,
        mail: MailLimit,
        secrets: Secrets,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, Unprepared> {
        Self::keeping_assets(
            storage,
            Carried::InTheDatabase,
            accounts,
            mailer,
            links_to,
            mail,
            InstanceLimits::default(),
            AssetSettings::default().keeping(accounts),
            secrets,
            clock,
        )
        .await
    }

    /// Assembled like `assembled`, but with the mail limit, the limits and the asset limits
    /// the operator chose, and the messages carried where the operator chose.
    #[allow(clippy::too_many_arguments)]
    pub async fn keeping_assets(
        storage: Storage,
        carried: Carried,
        accounts: Accounts,
        mailer: Arc<dyn Mailer>,
        links_to: Option<String>,
        mail: MailLimit,
        limits: InstanceLimits,
        assets: Keeping,
        secrets: Secrets,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, Unprepared> {
        let MessagingDatabase {
            needed,
            deliveries,
            leases: messaging_leases,
        } = messaging_database(&storage, &carried).await?;
        let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
        let publisher: Arc<dyn Publisher> = match &carried {
            Carried::InTheDatabase => dispatcher.clone(),
            Carried::By(carrier) => carrier.publisher(),
        };
        let messaging = Messaging {
            publisher,
            broadcasting: carried.broadcasting(),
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
            wiring::assemble_adjusted::<ProjectFeature>(&storage, &context, |ports| {
                projects_wiring::Ports {
                    starting_projects: limits.starting_projects,
                    projects_each_account: limits.projects_each_account,
                    ..ports
                }
            })
            .await?,
            wiring::assemble_adjusted::<SceneFeature>(&storage, &context, |ports| {
                scenes_wiring::Ports {
                    scenes_each_project: limits.scenes_each_project,
                    ..ports
                }
            })
            .await?,
            wiring::assemble::<IdeaFeature>(&storage, &context).await?,
            wiring::assemble::<BoardFeature>(&storage, &context).await?,
            wiring::assemble::<OutlineFeature>(&storage, &context).await?,
            wiring::assemble::<AppearanceFeature>(&storage, &context).await?,
            wiring::assemble::<StatisticsFeature>(&storage, &context).await?,
            wiring::assemble::<TrashFeature>(&storage, &context).await?,
            wiring::assemble_adjusted::<ReadingsFeature>(&storage, &context, |ports| {
                readings_wiring::Ports {
                    making_reading_copies: limits.making_reading_copies,
                    reading_copies_each_project: limits.reading_copies_each_project,
                    ..ports
                }
            })
            .await?,
            wiring::assemble_adjusted::<FeedbackFeature>(&storage, &context, |ports| {
                feedback_wiring::Ports {
                    giving_feedback: limits.giving_feedback,
                    ..ports
                }
            })
            .await?,
            wiring::assemble::<RefusalFeature>(&storage, &context).await?,
            wiring::assemble::<RebuildFeature>(&storage, &context).await?,
            assets_wiring::assembled_assets(
                &storage,
                &context,
                Keeping {
                    uploading: limits.uploading,
                    ..assets
                },
            )
            .await?,
        ];
        if let Some(members) = members {
            features.push(members.assembled);
        }
        let (accounts, recognising_guests) = match accounts {
            Accounts::On => {
                let accounts =
                    accounts_wiring::assembled_accounts(&storage, &context, mailer.clone())
                        .await?
                        .limiting_mail(mail.shared.limit_of(mail_limit::CODES))
                        .limiting_tries(limits.tries.of_accounts());
                features.push(
                    invitations_wiring::assembled_invitations(
                        &storage,
                        &context,
                        links_to.clone(),
                        limits.inviting,
                        limits.tries.inviting_an_address,
                    )
                    .await?,
                );
                features.push(
                    notifications_wiring::assembled_notifications(
                        &storage,
                        &context,
                        mailer.clone(),
                        links_to.clone(),
                        accounts
                            .core
                            .mail_limiter()
                            .apart(MAILING_NOTICES, mail.shared.limit_of(mail_limit::NOTICES)),
                    )
                    .await?,
                );
                let guests = guests_wiring::assembled_guests(
                    &storage,
                    &context,
                    mailer.clone(),
                    links_to.clone(),
                    mail.shared.limit_of(mail_limit::GUEST_LINKS),
                    limits.inviting,
                    limits.tries.of_guests(),
                )
                .await?;
                features.push(guests.assembled);
                features.push(
                    blocks_wiring::assembled_blocks(
                        &storage,
                        &context,
                        mailer,
                        links_to,
                        accounts
                            .core
                            .mail_limiter()
                            .apart(MAILING_THE_REST, mail.shared.left_to_the_rest()),
                        limits.tries.asking_for_address_links,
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
            carried,
            messaging_leases,
            features,
            accounts,
            recognising_guests,
            authorizer,
            flakiness: None,
            pool_each_feature: storage.pool_each_feature(),
            listeners_share_of_pool: messaging::LISTENERS_SHARE_OF_POOL,
            sign_up: SignUp::Open,
            served_build: None,
            largest_request: limits.largest_request,
            each_ip_address: limits.each_ip_address,
            needed: needed.into_iter().collect(),
        })
    }

    pub async fn in_memory(accounts: Accounts, clock: Arc<dyn Clock>) -> Self {
        Self::kept_in_memory(accounts, clock, None).await
    }

    /// Kept in memory like `in_memory`, every store joining `snapshots`.
    pub async fn snapshotted(
        accounts: Accounts,
        clock: Arc<dyn Clock>,
        snapshots: Snapshots,
    ) -> Self {
        Self::kept_in_memory(accounts, clock, Some(snapshots)).await
    }

    async fn kept_in_memory(
        accounts: Accounts,
        clock: Arc<dyn Clock>,
        snapshots: Option<Snapshots>,
    ) -> Self {
        Self::assembled(
            Storage::InMemory(snapshots),
            accounts,
            Arc::new(LoggingMailer),
            None,
            MailLimit::default(),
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

    /// Adds something the instance cannot work without to what it asks before it says it is ready.
    pub fn needing(mut self, needed: Arc<dyn Needed>) -> Self {
        self.needed.push(needed);
        self
    }

    /// Greets every live socket with the build of the client handed out beside the api.
    pub fn greeting_with(self, build: ServedBuild) -> Self {
        Self {
            served_build: Some(build),
            ..self
        }
    }

    pub fn refusing_on_purpose(self, flakiness: Flakiness) -> Self {
        Self {
            flakiness: Some(flakiness),
            ..self
        }
    }

    /// The listeners `app` registers, for whatever carries the messages to hand each its own.
    pub fn registered(&self) -> Arc<InProcessDispatcher> {
        self.dispatcher.clone()
    }

    pub fn clock(&self) -> Arc<dyn Clock> {
        self.clock.clone()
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
    /// and the chores of what carries the messages, with the messaging's leases.
    pub fn chores(&self) -> Vec<LeasedChores> {
        let messaging: Vec<Arc<dyn Chore>> = match &self.carried {
            Carried::InTheDatabase => Vec::new(),
            Carried::By(carrier) => {
                carrier.chores(self.messaging_leases.clone(), self.clock.clone())
            }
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

    /// Each feature's outbox, named after its feature.
    pub fn outboxes(&self) -> Vec<NamedOutbox> {
        self.features
            .iter()
            .filter_map(|feature| {
                feature.outbox.clone().map(|outbox| NamedOutbox {
                    feature: feature.named,
                    outbox,
                })
            })
            .chain(self.accounts.iter().map(|accounts| NamedOutbox {
                feature: "accounts",
                outbox: accounts.outbox.clone(),
            }))
            .collect()
    }
}

/// What the messaging keeps in a database of its own.
struct MessagingDatabase {
    /// The deliveries, kept there only with the messages in the database, otherwise in memory where none are queued.
    deliveries: Arc<dyn Deliveries>,
    leases: Arc<dyn ChoreLeases>,
    /// The database itself, to ask whether it answers; none where the work is kept in memory.
    needed: Option<Arc<dyn Needed>>,
}

#[cfg_attr(
    not(any(feature = "postgres", feature = "sqlite")),
    allow(unused_variables)
)]
async fn messaging_database(
    storage: &Storage,
    carried: &Carried,
) -> Result<MessagingDatabase, Unprepared> {
    #[cfg(any(feature = "postgres", feature = "sqlite"))]
    let in_the_database = matches!(carried, Carried::InTheDatabase);
    match storage {
        Storage::InMemory(snapshots) => {
            let deliveries = Arc::new(InMemoryDeliveries::new());
            wiring::snapshots::join(
                snapshots.as_ref(),
                "messaging/deliveries",
                deliveries.clone(),
            )?;

            Ok(MessagingDatabase {
                deliveries,
                leases: Arc::new(InMemoryChoreLeases::new()),
                needed: None,
            })
        }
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
                leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
                needed: Some(Arc::new(DatabaseNeeded::of(Arc::new(
                    transactions::PostgresTransactions::new(pool),
                )))),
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
                needed: None,
            })
        }
    }
}

pub fn app(adapters: Adapters) -> Router {
    let largest_request = adapters.largest_request;
    let needed = adapters.needed.clone();
    let told = ServiceModeDTO {
        accounts: adapters.accounts.as_ref().map(|accounts| AccountsModeDTO {
            sign_up: adapters.sign_up.told().to_owned(),
            can_set_up_totp: accounts.core.keeps_totp(),
            can_add_keys: accounts.core.keeps_keys(),
        }),
    };
    let service = Routes::new()
        .route(
            "/health",
            routing::get(health),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/ready",
            routing::get(move || {
                let needed = needed.clone();
                async move { crate::readiness::answer(&needed).await }
            }),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/mode",
            routing::get(move || mode(told.clone())),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        );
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
        adapters
            .dispatcher
            .listen(CountedListener::wrapping(TimeLimitedListener::wrapping(
                match adapters.flakiness {
                    Some(flakiness) => FlakyListener::wrapping(listener, flakiness),
                    None => listener,
                },
            )));
    }

    let routes = routes.merge(live::greeting_live_socket(
        Topics::of(topics),
        adapters.served_build,
    ));

    let holding_back =
        adapters
            .accounts
            .as_ref()
            .map(|accounts| crate::each_ip_address::HoldingBack {
                limiter: accounts.core.rate_limiter(
                    crate::each_ip_address::ASKING_EACH_IP_ADDRESS,
                    adapters.each_ip_address,
                ),
                clock: adapters.clock.clone(),
            });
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
    let api = routes.served();
    let api = match holding_back {
        Some(holding_back) => api.layer(middleware::from_fn_with_state(
            holding_back,
            crate::each_ip_address::holding_back,
        )),
        None => api,
    };
    let api = api
        .layer(DefaultBodyLimit::max(largest_request))
        .layer(middleware::map_response(
            move |response: Response| async move {
                crate::too_large_as_a_problem(response, largest_request)
            },
        ))
        .layer(middleware::from_fn_with_state(
            recognising,
            recognising_callers,
        ));

    Router::new().nest(
        "/api",
        api.fallback(no_such_route)
            .layer(crate::compressing::answers()),
    )
}

/// What a request carrying more than its route takes is refused as.
pub const REQUEST_TOO_LARGE: &str = "request-too-large";

/// Answers a request refused as too large with a problem, as every other refusal is answered,
/// where what refused it answered in plain text.
fn too_large_as_a_problem(response: Response, largest_request: usize) -> Response {
    let answered_as_a_problem = response
        .headers()
        .get(CONTENT_TYPE)
        .is_some_and(|kind| kind == serving::PROBLEM);
    if response.status() != StatusCode::PAYLOAD_TOO_LARGE || answered_as_a_problem {
        return response;
    }

    serving::Problem::too_large(
        REQUEST_TOO_LARGE,
        format!("a request carries at most {largest_request} bytes"),
    )
    .into_response()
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
        admission::recognise(&mut request, Recognised::SignedIn, Agent::Local);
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
mod snapshotted_tests;
#[cfg(test)]
mod worded_tests;
