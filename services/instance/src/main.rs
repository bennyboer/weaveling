use std::fmt::Display;
use std::net::SocketAddr;
use std::process;
use std::sync::Arc;
use std::time::Duration;

use axum::Extension;
use clock::SystemClock;
use metrics_exporter_prometheus::PrometheusHandle;
use socket_ends::Shutdown;
use tokio::net::TcpListener;
#[cfg(unix)]
use tokio::signal::unix::SignalKind;
use tower_http::trace::TraceLayer;
use weaveling_instance::{
    Accounts, Adapters, Backend, Chores, Mailing, Relays, Settings, Settling, Transport,
};

const SOCKETS_GIVEN_TO_CLOSE: Duration = Duration::from_secs(60);

async fn serving(settings: &Settings) -> (axum::Router, Relays, Vec<Arc<dyn Settling>>, Chores) {
    let backend = or_stop(settings.backend());
    let accounts = or_stop(settings.accounts());
    let mailing = or_stop(or_stop(settings.mailing()).ready_for(accounts));
    let sign_up = or_stop(settings.sign_up());
    let totp_key = or_stop(settings.totp_key());
    let secrets = or_stop(settings.secrets(&backend));
    let transport = or_stop(settings.transport());
    let key_ceremonies = or_stop(settings.key_ceremonies()).map(|ceremonies| {
        match or_stop(settings.passkey_sealing_key()) {
            Some(key) => ceremonies.sealing_sign_ins_with(key),
            None => {
                tracing::warn!(
                    "no passkey sealing key is set, so a sign-in by passkey begun on one instance cannot be finished on another; give every instance the same key, see weaveling.example.toml"
                );
                ceremonies
            }
        }
    });
    match accounts {
        Accounts::On => {
            tracing::info!(
                "keeping the work {backend}, {transport}, {accounts}, {sign_up}, {mailing}"
            );
            if mailing == Mailing::Logged {
                tracing::warn!(
                    "every mail is written to the log, codes and invitation links in it: whoever reads the log can sign in as anyone; only ever for development"
                );
            }
            if totp_key.is_none() {
                tracing::warn!(
                    "no TOTP key is set, so two-step sign-in cannot be set up; see weaveling.example.toml"
                );
            }
            if key_ceremonies.is_none() {
                tracing::warn!(
                    "no public URL is set, so no key or passkey can be added and nobody invited; see weaveling.example.toml"
                );
            }
        }
        Accounts::Off => {
            tracing::info!("keeping the work {backend}, {transport}, {accounts}, {mailing}")
        }
    }
    if matches!(transport, Transport::Nats { .. }) {
        match backend {
            Backend::InMemory => tracing::warn!(
                "the messages travel on NATS while the work is kept in memory: a restart empties the work, but the stream keeps its messages, so the listeners may hear of things that are gone"
            ),
            Backend::Sqlite { .. } => tracing::warn!(
                "the messages travel on NATS while the work is kept in SQLite: this pairing works, but is tested only with PostgreSQL"
            ),
            Backend::Postgres { .. } => {}
        }
    }
    let messages = or_stop(
        transport
            .connected()
            .await
            .map_err(|why| format!("the messages cannot travel on NATS: {why}")),
    );
    let storage = or_stop(backend.storage());
    let mut adapters = Adapters::keeping_assets(
        storage,
        messages.carried(),
        accounts,
        or_stop(mailing.mailer()),
        settings.public_url(),
        or_stop(settings.mail_limit()),
        or_stop(settings.limits()),
        or_stop(settings.assets()).keeping(accounts),
        secrets,
        Arc::new(SystemClock),
    )
    .await
    .unwrap_or_else(|why| panic!("{why}"));
    adapters = adapters.signing_up(sign_up);
    if let Some(needed) = messages.needed() {
        adapters = adapters.needing(needed);
    }
    if let Some(key) = totp_key {
        adapters = adapters.sealing_totp_secrets(key);
    }
    if let Some(ceremonies) = key_ceremonies {
        adapters = adapters.holding_key_ceremonies(ceremonies);
    }
    adapters =
        adapters.sharing_the_pool_with_listeners(or_stop(settings.listeners_share_of_pool()));
    let build = settings
        .client()
        .and_then(|client| weaveling_instance::served_build(&client));
    weaveling_instance::telling_the_build(build.as_ref().map(|build| build.name.as_str()));
    if let Some(build) = build {
        adapters = adapters.greeting_with(build);
    }
    if let Some(flakiness) = or_stop(settings.flakiness()) {
        tracing::warn!("flakiness is set: listeners refuse messages on purpose");
        adapters = adapters.refusing_on_purpose(flakiness);
    }
    if let Some(code) = adapters
        .draw_operator_code()
        .await
        .unwrap_or_else(|why| panic!("{why}"))
    {
        tracing::warn!(
            "there is no operator yet: open /setup and enter the code {}",
            code.as_str()
        );
    }
    let outboxes = adapters.outboxes();
    let consuming = messages
        .consuming(&adapters)
        .with_consumers_for_each_listener(or_stop(settings.consumers_for_each_listener()))
        .handling_at_most_at_once(or_stop(settings.messages_handled_at_once()));
    let settling = adapters.settling();
    let chores = adapters.chores();
    let mut routes = weaveling_instance::timing_the_answers(weaveling_instance::app(adapters))
        .layer(TraceLayer::new_for_http());
    let consumers = or_stop(
        consuming
            .ready()
            .await
            .map_err(|why| format!("the listeners cannot hear their messages: {why}")),
    );
    if let Some(client) = settings.client() {
        tracing::info!("handing out the client built in {}", client.dir.display());
        routes = weaveling_instance::serving_the_client(routes, client);
    }
    let routes = weaveling_instance::answering_only_its_own(
        routes,
        settings.public_url().as_deref(),
        or_stop(settings.hosts()),
    );
    let routes = weaveling_instance::shielded(
        routes,
        settings.public_url().as_deref(),
        settings.client().and_then(|client| client.changes_told_at),
    );
    let routes = if or_stop(settings.sign_in_over_plain_http()) {
        tracing::warn!(
            "sign-in over plain http is on: session cookies go out without Secure, so whoever listens on the network can take them and act as whoever they belong to; only ever on a network you trust"
        );
        weaveling_instance::signing_in_over_plain_http(routes)
    } else {
        routes
    };

    (
        routes,
        Relays::started(
            outboxes,
            |stopped| consumers.run(stopped),
            backend.cadence(),
        ),
        settling,
        Chores::started(chores, Arc::new(SystemClock)),
    )
}

async fn serve_the_metrics(listen: SocketAddr, counted: PrometheusHandle) {
    let listener = or_stop(
        TcpListener::bind(listen)
            .await
            .map_err(|why| format!("cannot serve the metrics at {listen}: {why}")),
    );
    tracing::info!(
        "serving the metrics on http://{}/metrics",
        listener.local_addr().expect("should have a local address")
    );
    tokio::spawn(async move {
        if let Err(why) =
            axum::serve(listener, weaveling_instance::serving_the_metrics(counted)).await
        {
            tracing::error!(%why, "the metrics could not be served");
        }
    });
}

fn or_stop<T>(settled: Result<T, impl Display>) -> T {
    settled.unwrap_or_else(|why| {
        eprintln!("{why}");
        process::exit(2)
    })
}

#[tokio::main]
async fn main() {
    let settings = or_stop(Settings::of_this_process());
    weaveling_instance::logging(or_stop(settings.log_format()));
    let listen = or_stop(settings.listen());
    let metrics =
        or_stop(settings.metrics_listen()).map(|listen| (listen, weaveling_instance::counting()));
    let (routes, relays, settling, chores) = serving(&settings).await;
    let shutdown = Shutdown::new();
    let routes = routes.layer(Extension(shutdown.clone()));

    let listener = or_stop(
        TcpListener::bind(listen)
            .await
            .map_err(|why| format!("cannot listen at {listen}: {why}")),
    );
    tracing::info!(
        "listening on http://{}",
        listener.local_addr().expect("should have a local address")
    );
    if let Some((listen, counted)) = metrics {
        serve_the_metrics(listen, counted).await;
    }

    axum::serve(
        listener,
        routes.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown({
        let shutdown = shutdown.clone();
        async move {
            interrupted().await;
            shutdown.close();
        }
    })
    .await
    .expect("should serve");

    if tokio::time::timeout(SOCKETS_GIVEN_TO_CLOSE, shutdown.drained())
        .await
        .is_err()
    {
        tracing::warn!("some sockets did not close in time, so what they were writing may be lost");
    }
    tracing::info!("the sockets have closed");
    stop(settling, relays, chores).await;
}

async fn stop(settling: Vec<Arc<dyn Settling>>, relays: Relays, chores: Chores) {
    chores.stop().await;
    tracing::info!("the chores have stopped");

    for settled in settling {
        settled.settle().await;
    }
    tracing::info!("what was still in memory is settled");

    relays.stop().await;
    tracing::info!("the outbox relays have stopped");
}

async fn interrupted() {
    tokio::select! {
        () = ctrl_c() => {}
        () = terminated() => {}
    }

    tracing::info!("shutting down");
}

async fn ctrl_c() {
    tokio::signal::ctrl_c()
        .await
        .expect("should listen for ctrl-c");
}

#[cfg(unix)]
async fn terminated() {
    tokio::signal::unix::signal(SignalKind::terminate())
        .expect("should listen for a request to terminate")
        .recv()
        .await;
}

#[cfg(not(unix))]
async fn terminated() {
    std::future::pending::<()>().await;
}
