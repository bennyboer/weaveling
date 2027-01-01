# trash-support

What a feature heard lies in another feature's trash, so it can leave those things out of what it shows.

Ideas and scenes go into their feature's trash for a while before they are deleted for good. Features that show them, such as statistics, appearances and readings, hear `scene.trashed` and `scene.restored` and keep the thing itself, but leave it out while it lies in the trash. Before this library, each of them kept the same workkeeping in a table of its own.

**One table for every kind.** Each feature that uses it creates the table `known_trash (kind, id, in_the_trash, version)` in its own database, beside its `tombstones` table. The kind is the kind of thing, such as `scene`, with the same name its tombstone has.

- **`KnownTrash` is how it is noted and read.**
  - `note(transaction, kind, id, in_the_trash, version)` notes whether a thing lies in the trash, as told at the thing's own version. What was told at an older or the same version as the last changes nothing, so a late message cannot undo a newer one. A thing whose tombstone is laid is gone for good, and nothing is noted of it. It answers whether it noted.
  - `in_the_trash_among(within, kind, ids)` tells which of the ids lie in the trash.
  - `forget(transaction, kind, id)` forgets a thing deleted for good, in the transaction that forgets the rest of it and lays its tombstone.
- **A feature's own queries may join `known_trash`**, filtered by kind and `in_the_trash`, to leave out what lies in the trash.

`InMemoryKnownTrash` shares the feature's `InMemoryTombstones`; `PostgresKnownTrash` and `SqliteKnownTrash` read the `tombstones` table in the same database. Each migrates with a ledger of its own, as the tombstones do. The suite holds all three to the same cases.

**What is not this stays apart.** The owning features keep their own trash and when each thing falls due in [trash-keeping](../trash-keeping/README.md), and the [trash feature](../../features/trash/README.md) keeps what it lists with titles and who deleted each thing.
