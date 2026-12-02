# admitting

Who may call which route. Every route lists the callers it admits, always, so none reads as open to anyone while it is not, and none is open to anyone without saying so.

**The caller is recognised once, before routing.** The service looks at the request's cookies and marks it with `recognise(request, Recognised::SignedIn, agent)` for an account signed in, or `Recognised::Guest` for a guest. A request it cannot place stays unmarked: nobody is signed in. Recognising refuses nobody.

**Each route admits whom it lists.** A feature builds its routes as `Routes`, not as a bare `axum::Router`:

**`route(path, method_router, &[...])`** admits exactly the callers listed:

- `Caller::SignedIn`, an account signed in, or anyone where the instance runs without accounts;
- `Caller::Guest`, a guest signed in through their own session;
- `Caller::Anyone`, signed in or not.

Everyone else is refused with `401`: `not-signed-in` (`NOT_SIGNED_IN`), or `guests-no-session` (`NO_GUEST_SESSION`) where a route admits guests alone. A caller admitted acts as the `Agent` recognised, which the handler takes as `Extension<Agent>`.

One path may hold several routes, each for its own methods and callers. A reading copy is read by guests too, and deleted only by callers signed in:

```rust
use admitting::Caller::{Guest, SignedIn};
use admitting::Routes;

Routes::new()
    .route("/readings/copies/{copy}", routing::delete(delete_copy), &[SignedIn])
    .route("/readings/copies/{copy}", routing::get(reading_copy), &[SignedIn, Guest])
    .with_state(readings)
```

The service serves them with `served()`, under its middleware that recognises the caller.

**In a feature's tests**, `served_as(agent)` serves the routes with every call recognised as that agent, a guest as a guest and anyone else as signed in, so the routes admit as they would in the service. Tests that send real session cookies serve them through `accounts_rest::recognising` or `guests_rest::recognising`, which recognise the caller by their session as the service does.
