use axum::Router;
use axum::extract::Request;
use axum::middleware;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;
use eventsourcing::Agent;
use futures_util::future::Either;
use serving::Problem;
use std::time::Duration;

#[cfg(test)]
mod tests;

/// Refused to a caller a route does not admit, where it admits callers signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

/// Refused to a caller a route does not admit, where it admits guests alone.
pub const NO_GUEST_SESSION: &str = "guests-no-session";

/// Answered where a route took longer than its time limit allows.
pub const TOOK_TOO_LONG: &str = "took-too-long";

/// How many seconds a caller is asked to wait before trying again, once a route took too long.
pub const TRY_AGAIN_AFTER_SECONDS: u64 = 5;

/// Whom a route admits: callers signed in, guests, or anyone at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// An account signed in, or anyone where the instance runs without accounts.
    SignedIn,
    /// A guest signed in through their own session.
    Guest,
    /// Anyone, signed in or not.
    Anyone,
}

/// How long a route may take to answer, unless it says otherwise.
pub const USUAL_TIME_LIMIT: Duration = Duration::from_secs(30);

/// How long a route may take to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeLimit {
    /// The route answers within this time, or not at all.
    Within(Duration),
    /// The route streams for as long as it needs, such as an upload, a download or a socket.
    Streaming,
}

impl Default for TimeLimit {
    fn default() -> Self {
        TimeLimit::Within(USUAL_TIME_LIMIT)
    }
}

/// What a route says about itself: whom it admits and how long it may take.
#[derive(Debug, Clone, Copy)]
pub struct RouteOptions {
    pub admitted: &'static [Caller],
    pub limit: TimeLimit,
}

/// Who called, as the service recognised them before routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recognised {
    SignedIn,
    Guest,
}

/// Marks a request as made by a caller recognised as signed in or as a guest, acting as the agent given.
/// A request never marked was made by nobody signed in.
pub fn recognise(request: &mut Request, recognised: Recognised, agent: Agent) {
    request.extensions_mut().insert(recognised);
    request.extensions_mut().insert(agent);
}

/// A feature's routes, each admitting the callers it lists, and nobody else.
/// The service recognises the caller once, before routing, and refuses nobody (`recognise`);
/// each route then admits the callers it lists, and refuses everyone else.
#[derive(Clone)]
pub struct Routes<S = ()> {
    router: Router<S>,
}

impl<S: Clone + Send + Sync + 'static> Default for Routes<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Clone + Send + Sync + 'static> Routes<S> {
    pub fn new() -> Self {
        Self {
            router: Router::new(),
        }
    }

    /// A route for the callers its options list, everyone else refused.
    /// One path may take several, each for its own methods, callers and time limit.
    pub fn route(self, path: &str, method_router: MethodRouter<S>, options: RouteOptions) -> Self {
        let admitted = options.admitted;
        let admitting = method_router.layer(middleware::from_fn(move |request, next| {
            admit(admitted, request, next)
        }));
        let limited = match options.limit {
            TimeLimit::Within(limit) => {
                admitting.layer(middleware::from_fn(move |request, next| {
                    answer_within(limit, request, next)
                }))
            }
            TimeLimit::Streaming => admitting,
        };
        Self {
            router: self.router.route(path, limited),
        }
    }

    /// Other routes under a path, each admitting whom it says.
    pub fn nest(self, path: &str, other: Routes<S>) -> Self {
        Self {
            router: self.router.nest(path, other.router),
        }
    }

    pub fn merge(self, other: Routes<S>) -> Self {
        Self {
            router: self.router.merge(other.router),
        }
    }

    pub fn with_state<S2>(self, state: S) -> Routes<S2> {
        Routes {
            router: self.router.with_state(state),
        }
    }
}

impl Routes {
    /// The routes, for the service to serve once it recognises who calls.
    pub fn served(self) -> Router {
        self.router
    }

    /// The routes, every call recognised as made by the agent given, a guest as a guest and anyone else as signed in,
    /// as a feature's tests call them.
    pub fn served_as(self, agent: Agent) -> Router {
        let recognised = match agent {
            Agent::Guest(_) => Recognised::Guest,
            _ => Recognised::SignedIn,
        };

        self.router.layer(middleware::from_fn(
            move |mut request: Request, next: Next| {
                recognise(&mut request, recognised, agent.clone());
                next.run(request)
            },
        ))
    }
}

async fn admit(admitted: &'static [Caller], request: Request, next: Next) -> Response {
    let recognised = request.extensions().get::<Recognised>().copied();
    let admits = admitted.contains(&Caller::Anyone)
        || match recognised {
            Some(Recognised::SignedIn) => admitted.contains(&Caller::SignedIn),
            Some(Recognised::Guest) => admitted.contains(&Caller::Guest),
            None => false,
        };

    if admits {
        next.run(request).await
    } else {
        refusal(admitted).into_response()
    }
}

async fn answer_within(limit: Duration, request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let answering = std::pin::pin!(next.run(request));
    let waiting = std::pin::pin!(runtime::sleep(limit));
    match futures_util::future::select(answering, waiting).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => {
            tracing::warn!(%method, path, ?limit, "a request took longer than its time limit");
            Problem::unavailable(
                TOOK_TOO_LONG,
                "this took too long, try again in a moment",
                TRY_AGAIN_AFTER_SECONDS,
            )
            .into_response()
        }
    }
}

fn refusal(admitted: &[Caller]) -> Problem {
    if admitted == [Caller::Guest] {
        Problem::unauthorized(NO_GUEST_SESSION, "only a guest signed in may do this")
    } else {
        Problem::unauthorized(NOT_SIGNED_IN, "sign in first")
    }
}
