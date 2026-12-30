# rebuilds-support

Rebuilds a feature's lists from the event streams it owns, and tells how each rebuild stands.

A list such as the scene catalog is kept from messages. When its shape changes, or when it went wrong, it is rebuilt in place. There are no shadow tables, so every change to a list's table must be one the old version can still run against.

**A list says how it is rebuilt by implementing `Rebuild`.**
- `named()` is the list's own name, such as `scene-catalog`.
- `listeners()` names the listeners that keep the list from what they hear, such as `catalogue-scene`. A finished rebuild lets go of the refusals they gave up before it started.
- `shape()` is the shape the list has in this version. Raising it rebuilds the list by itself, once the version runs. A list never rebuilt counts as shape 0.
- `about()` tells about how many entries the list keeps, for the progress bar.
- `streams_after(after, at_most)` and `kept_after(after, at_most)` page through the ids of the streams and of the entries kept, in the order of their bytes. A PostgreSQL table keeps its ids `COLLATE "C"` so its order is the same.
- `recatalogue(id)` writes one entry whole again from the latest state of its stream, or forgets it when the stream is gone or the aggregate was deleted.

**`RebuildLists` is the chore that rebuilds them.** A feature hands it over through `wiring` with all its lists, named after the feature, such as `rebuild-scene-lists`. Every `LOOKED_AT_EVERY` it looks at each list:
- A list of an older shape starts a rebuild, started automatically.
- A rebuild walks both pages of ids at once, `IDS_EACH_STEP` at a time, and writes every id again once. The walk stops a step at the last id of a full page, since an id after it may not be found yet. After each step it keeps where it is, so a rebuild goes on where it stopped after a restart.
- A round walks for at most `WALKED_FOR_AT_MOST`, inside the chore's lease.
- An entry that cannot be written is counted, and the first `MOST_FAILED_TOLD` are named by their ids. The rebuild goes on. There is no cancel and no pause.

**An operator starts a rebuild by asking for it.** The rebuilds feature sends `rebuild.requested` with the list and the operator's account. `RebuildLists::on_request(named)` is the listener that hears it in the feature keeping the list, such as `start-scene-rebuilds`. It starts the rebuild, and the chore walks it from the next round on. A request for another feature's list, for a list running now or for one started since the request is left alone, so a request heard twice starts one rebuild.

**Each change is told as `list-rebuild.changed`**, carrying the whole `ListRebuild`. Every list is also told once after an instance started, so the rebuilds feature knows every list. Each change counts `changes` up past the one before, so a change heard late does not undo a newer one.

**`RebuildRuns` keeps one run for each list**, in the table `rebuilds (list, changes, run)` in the feature's own database, with a migration ledger of its own, `_sqlx_migrations_rebuilds`. A run is kept only if its `changes` are still those it was read with. So the chore never writes over a rebuild an operator just started, and leaves that run for its next round. It comes on PostgreSQL, SQLite and in memory, held to one conformance suite.
