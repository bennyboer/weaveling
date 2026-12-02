# admitting

Who may call which route. Every route admits only callers signed in, unless it lists others itself. So a route nobody thought about stays closed.

**The caller is recognised once, before routing.** The service looks at the request's cookies and marks it with `recognise(request, Recognised::SignedIn, agent)` for an account signed in, or `Recognised::Guest` for a guest. A request it cannot place stays unmarked: nobody is signed in. Recognising refuses nobody.

**Each route admits whom it lists.** A feature builds its routes as `Routes`, not as a bare `axum::Router`:

- **`route(path, method_router)`** admits callers signed in alone: an account, or anyone where the instance runs without accounts.
- **`route_with_custom_admission(path, method_router, &[...])`** admits exactly the callers listed:
  - `Caller::SignedIn`, as above;
  - `Caller::Guest`, a guest signed in through their own session;
  - `Caller::Anyone`, signed in or not.

Everyone else is refused with `401`: `not-signed-in` (`NOT_SIGNED_IN`), or `guests-no-session` (`NO_GUEST_SESSION`) where a route admits guests alone. A caller admitted acts as the `Agent` recognised, which the handler takes as `Extension<Agent>`.

One path may hold several routes, each for its own methods and callers. A reading copy is read by guests too, and deleted only by callers signed in:

```rust
use admitting::Caller::{Guest, SignedIn};
use admitting::Routes;

Routes::new()
    .route("/readings/copies/{copy}", routing::delete(delete_copy))
    .route_with_custom_admission(
        "/readings/copies/{copy}",
        routing::get(reading_copy),
        &[SignedIn, Guest],
    )
    .with_state(readings)
```

The service serves them with `served()`, under its middleware that recognises the caller.
