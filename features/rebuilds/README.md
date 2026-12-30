# rebuilds

This feature shows an operator how the rebuild of every list stands, and lets them ask for one. *Rebuilds, drafted with the user on 2026-12-29.*

It rebuilds nothing itself. Each feature rebuilds its own lists with [rebuilds-support](../../libraries/rebuilds-support/README.md) and tells how each rebuild stands. This feature keeps what they tell, and passes an operator's request on.

- **`keep-list-rebuilds`** receives `list-rebuild.changed`. Each message carries the whole state of one list's rebuild. It is kept unless a later change of the same list is kept already, by its `changes`. So a change told late does not undo a newer one.
- `GET /rebuilds` returns every list, by its feature and then its name. Each says its shapes, how it stands, who started it and when, how far it is, and the ids that failed. A run that has not moved on for `STUCK_AFTER` (10 minutes) is told as stuck.
- `GET /rebuilds/summary` tells how many lists are rebuilt now or wait to be, for the status bar.
- `POST /rebuilds/{list}` asks the feature keeping the list to rebuild it. It sends `rebuild.requested` through the feature's outbox, and the feature starts the rebuild when it hears it. A list no feature told of is refused with `rebuild-unknown-list`. A list being walked already is refused with `rebuild-already-running`. A copy waiting for its owner may be asked for again, so it asks the owner once more.
- The topic `rebuilds` on the one socket, `/api/live`, tells a follower once a change is committed. The follower then asks for the rebuilds again.

**It keeps one list, `list_rebuilds`.** Each list has one row: its name, its feature, whether it runs, its `changes` and the rebuild as told. The row is replaced whenever the feature tells the list again. A list taken out of Weaveling keeps its last row. It comes in memory, on PostgreSQL and on SQLite.

**It keeps an operator's account id.** A rebuild an operator asked for names the operator's account as who started it. The dialog shows "started by you" or "started by an operator" from it. Nothing else of the operator is kept.

**Only operators.** Every route asks the [`Authorizer`](../../libraries/authorizing) whether the agent operates the instance. Anyone else gets a 403 `not-an-operator`. Without accounts, everyone is allowed. Who operates is kept by the feature itself through [`access`](../../libraries/access/README.md): `rebuilds-remember-operators` receives the accounts' changes to who is an operator.

**Heard once.** `keep-list-rebuilds` and `rebuilds-remember-operators` are `KeptHandler`s run through [`inbox::Inboxed`](../../libraries/inbox/README.md). The change and the record of having received the message commit together. The chore `forget-old-rebuilds-hearings` deletes old records, and `forget-old-rebuild-tombstones` the old tombstones of who operates.

**Crates:** `core` (`RebuildsCore`, the catalog port, the asking port) · `contract` (DTOs and refusals, shared with the client) · `adapters/catalog` (in memory, PostgreSQL and SQLite) · `adapters/messaging` (the listeners, and asking through the outbox) · `adapters/rest` (the routes and the live topic) · `wiring`.
