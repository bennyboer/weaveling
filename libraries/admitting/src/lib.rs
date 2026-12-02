use axum::Router;
use axum::extract::Request;
use axum::middleware;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;
use eventsourcing::Agent;
use serving::Problem;

#[cfg(test)]
mod tests;

/// Refused to a caller a route does not admit, where it admits callers signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

/// Refused to a caller a route does not admit, where it admits guests alone.
pub const NO_GUEST_SESSION: &str = "guests-no-session";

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

    /// A route for the callers listed, everyone else refused.
    /// One path may take several, each for its own methods and callers.
    pub fn route(
        self,
        path: &str,
        method_router: MethodRouter<S>,
        admitted: &'static [Caller],
    ) -> Self {
        Self {
            router: self.router.route(
                path,
                method_router.layer(middleware::from_fn(move |request, next| {
                    admit(admitted, request, next)
                })),
            ),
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

/// Every route of a router built before `Routes`, admitting the callers listed alike.
// TODO G5c: gone once every feature builds its routes as `Routes`.
pub fn admitting_every_route(router: Router, admitted: &'static [Caller]) -> Router {
    if !router.has_routes() {
        return router;
    }

    router.route_layer(middleware::from_fn(move |request, next| {
        admit(admitted, request, next)
    }))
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

fn refusal(admitted: &[Caller]) -> Problem {
    if admitted == [Caller::Guest] {
        Problem::unauthorized(NO_GUEST_SESSION, "only a guest signed in may do this")
    } else {
        Problem::unauthorized(NOT_SIGNED_IN, "sign in first")
    }
}
