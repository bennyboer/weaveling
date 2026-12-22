# chores

Background work that a feature hands over to the service. The service runs it from time to time, separate from any request.

A **`Chore`** has a name. Its `every()` says how often it runs. Its `carry_out()` does the work once and returns how many things it cleared. A feature hands over its chores through `wiring`, the same way it hands over its listeners.

**`Chores::started(chores)`** gives each chore its own loop. Each chore runs at once, and then again each time its `every` interval has passed. So an hourly chore never waits for a daily one. The number of things a chore cleared is logged. If a chore fails, a warning is logged and the chore runs again next time. A failing chore does not keep any other chore from running. **`stop()`** ends every loop at once. It does not wait for a slow chore's next turn.

This is how a service runs the chores its features hand over:

```rust
let chores = Chores::started(wired.chores);
chores.stop().await;
```

A chore is for upkeep that nobody asked for at a specific moment. Deleting data that has long been settled is an example. Work that must happen before the server stops belongs in `wiring::Settling` instead.

The chore that forgets old tombstones lives in [tombstones](../tombstones/README.md).
