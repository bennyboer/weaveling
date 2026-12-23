# chores

Background work that a feature hands over to the service. The service runs it from time to time, separate from any request.

A **`Chore`** has a name. Its `every()` says how often it runs. Its `carry_out()` does the work once and returns how many things it cleared. A feature hands over its chores through `wiring`, the same way it hands over its listeners.

**`Chores::started(leased, clock)`** gives each chore its own loop. Each chore runs at once, and then again each time its `every` interval has passed. So an hourly chore never waits for a daily one. The number of things a chore cleared is logged. If a chore fails, a warning is logged and the chore runs again next time. A failing chore does not keep any other chore from running. **`stop()`** ends every loop at once. It does not wait for a slow chore's next turn.

**Of all instances, one does a chore each time round.** Several instances can serve the same databases. Before each run, a chore takes the lease named after it for as long as its `every`. It keeps the lease after the run, so another instance that comes round sooner finds it held and skips its turn. That instance tries again once the lease runs out, not a whole `every` later. So an instance that is restarted often still does its chores, and one that stops never holds a lease for good.

- **`ChoreLeases` keeps the leases.** `take(lease, now, until)` takes a lease unless it is held past `now`, and tells until when it is held otherwise. `hand_back(lease)` gives a lease up early, and tells whether there was one. A chore may take leases of its own, as the stream's alarm in [jetstream](../jetstream/README.md) does.
- **Each feature keeps the table `chore_leases` in its own database.** Its schema lists the migrations of `chores::postgres` and `chores::sqlite`, which keep a ledger of their own. The leases sit in the feature's `Ports` beside its other stores, and `Feature::chore_leases` hands them to `wiring`. `InMemoryChoreLeases`, `PostgresChoreLeases` and `SqliteChoreLeases` pass one suite.
- **A lease is never deleted, except by `hand_back`.** Each chore keeps one row, written over each time round, so the table does not grow. A chore removed or renamed leaves its row behind for good. That row is small and nothing reads it again, so it stays.
- **`LeasedChores` groups the chores of one database with its leases.** `wiring` hands out one group for each feature.

This is how a service runs the chores its features hand over:

```rust
let chores = Chores::started(adapters.chores(), Arc::new(SystemClock));
chores.stop().await;
```

A chore is for upkeep that nobody asked for at a specific moment. Deleting data that has long been settled is an example. Work that must happen before the server stops belongs in `wiring::Settling` instead.

The chore that forgets old tombstones lives in [tombstones](../tombstones/README.md).
