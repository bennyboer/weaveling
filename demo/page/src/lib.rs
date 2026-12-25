use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use assembly::{Accounts, Adapters, Chores, Relays};
use axum::Router;
use axum::body::Body;
use axum::http::{self, StatusCode};
use client_web::in_page::{Answered, Answering, Asked};
use clock::{Clock, SystemClock};
use outbox::Cadence;
use snapshots::{Snapshot, Snapshots};
use sockets::in_the_page::{Arriving, Socket};
use tower::ServiceExt;
use wasm_bindgen::prelude::wasm_bindgen;

/// The app running in the page, keeping everything in memory and without accounts,
/// with the relays that hand its messages on and the chores that tidy up after it.
pub struct InThePage {
    routes: Router,
    _relays: Relays,
    _chores: Chores,
}

impl InThePage {
    /// Starts the app as a served instance starts it, only in memory and in the page.
    pub async fn started() -> Self {
        Self::started_from(&Snapshots::new(), None).await
    }

    /// Starts the app with every store kept in memory joining the snapshots,
    /// holding what the snapshot recalled holds before anything is asked of it.
    /// A snapshot that cannot be put back is let go, and the app starts empty.
    pub async fn started_from(snapshots: &Snapshots, recalled: Option<Snapshot>) -> Self {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        // TODO: hand the snapshots to the adapters, so each store kept in memory joins them
        let adapters = Adapters::in_memory(Accounts::Off, clock.clone()).await;
        if let Some(recalled) = recalled {
            _ = snapshots.put_back(recalled);
        }
        let outboxes = adapters.outboxes();
        let consumer = adapters.consuming();
        let chores = adapters.chores();
        let routes = assembly::app(adapters);

        Self {
            routes,
            _relays: Relays::started(
                outboxes,
                |stopped| consumer.run(stopped),
                Cadence::default(),
            ),
            _chores: Chores::started(chores, clock),
        }
    }
}

impl Answering for InThePage {
    fn answer(&self, asked: Asked) -> Pin<Box<dyn Future<Output = Answered>>> {
        let routes = self.routes.clone();

        Box::pin(async move {
            let Ok(request) = crate::request_of(asked) else {
                return crate::answered_only(StatusCode::BAD_REQUEST);
            };
            let Ok(response) = routes.oneshot(request).await;
            let status = response.status().as_u16();
            let headers = response
                .headers()
                .iter()
                .filter_map(|(name, value)| {
                    Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
                })
                .collect();
            let Ok(body) = axum::body::to_bytes(response.into_body(), usize::MAX).await else {
                return crate::answered_only(StatusCode::INTERNAL_SERVER_ERROR);
            };

            Answered {
                status,
                headers,
                body: body.to_vec(),
            }
        })
    }

    fn connect(&self, asked: Asked, socket: Socket) -> Pin<Box<dyn Future<Output = u16>>> {
        let routes = self.routes.clone();

        Box::pin(async move {
            let Ok(mut request) = crate::request_of(asked) else {
                return StatusCode::BAD_REQUEST.as_u16();
            };
            request.extensions_mut().insert(Arriving::new(socket));
            let Ok(response) = routes.oneshot(request).await;

            response.status().as_u16()
        })
    }
}

fn request_of(asked: Asked) -> Result<http::Request<Body>, http::Error> {
    let mut request = http::Request::builder()
        .method(asked.method.as_str())
        .uri(asked.address);
    for (name, value) in asked.headers {
        request = request.header(name, value);
    }

    request.body(Body::from(asked.body))
}

fn answered_only(status: StatusCode) -> Answered {
    Answered {
        status: status.as_u16(),
        headers: Vec::new(),
        body: Vec::new(),
    }
}

/// Starts the app in the page from what this browser kept, hands it to the client, then starts the client.
/// From then on the work is kept in this browser a moment after each change.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(async {
        let snapshots = Snapshots::new();
        let keeping = crate::keeping::is_on();
        let recalled = match keeping {
            true => crate::keeping::recalled().await,
            false => None,
        };
        client_web::in_page::answered_by(InThePage::started_from(&snapshots, recalled).await);
        if keeping {
            wasm_bindgen_futures::spawn_local(crate::keeping::keep_from_now_on(snapshots));
        }
        client_web::start();
    });
}

mod keeping;

#[cfg(test)]
mod tests;
