# tombstones

The tombstones a feature lays for what died, so a message about it heard late brings nothing back.

Listeners hear messages in any order. When a feature hears that something was deleted, it forgets what it kept of it and lays a tombstone. A message about the same thing that arrives later, such as a rename sent before the deletion, finds the tombstone and changes nothing. Before this library, every feature and support library kept a tombstone table of its own for each kind of thing.

**One table for every kind.** Each feature creates the table `tombstones (kind, id, laid_at)` in its own database. The kind is the kind of thing that died, such as `idea`, `scene`, `reading-copy` or `project`. Within one database, two kinds must not share a name. The support libraries lay their tombstones in the same table, so a feature's tombstone chore forgets them all at once.

- **`Tombstones` is how they are laid and read.**
  - `lay(transaction, kind, id, at)` lays a tombstone in the caller's [transaction](../transactions/README.md). A tombstone laid already keeps its first time.
  - `lay_again(transaction, kind, id, at)` lays a tombstone, or moves the time of one laid already to the later of the two. It is for what can be forgotten again after it came back, such as a guest who joins again, where a guard compares the tombstone's time with when the thing came back.
  - `laid_among(within, kind, ids)` and `is_laid(within, kind, id)` tell which ids of a kind died, while their tombstones last. A read takes the caller's transaction if it has one, so it sees what that transaction wrote.
  - `laid_at(within, kind, id)` tells when the tombstone of one id was laid, for a guard that compares it. A feature's SQL compares `laid_at` in its own statement instead.
  - `forget_laid_before(transaction, before, at_most)` deletes old tombstones of every kind, the oldest first. Each feature's tombstone chore calls it once no late message can arrive any more.
- **A feature's own queries may join `tombstones`**, filtered by kind, to leave out what died.

**`ForgetOldTombstones` is the chore that forgets them.** A feature hands it over through `wiring`, named after the feature, such as `forget-old-board-tombstones`. `ForgetOldTombstones::of(named, keeper, forget, clock)` takes the core and its own forgetting method, so the core needs no dependency on chores. The inbox hands over the same chore for the messages it heard.

```rust
ForgetOldTombstones::of(
    "forget-old-board-tombstones",
    boards.clone(),
    |boards: BoardsCore, before, at_most| async move {
        boards.forget_tombstones_laid_before(before, at_most).await
    },
    context.clock.clone(),
)
```

The chore runs hourly. It forgets the tombstones laid more than `TOMBSTONES_KEPT_FOR` ago. That is one day longer than `messaging::RETRIABLE_FOR`. The reasons:

- A refused change older than `messaging::RETRIABLE_FOR` is not retried.
- The extra day covers a change that happened a little after the tombstone was laid. An example is a scene that links an idea which was just discarded.
- So no message about a forgotten tombstone can still arrive.

A tombstone's time is when the thing went away, the `occurred_at` of the message that told it. Where a deletion may be heard late, as with projects, the tombstone is laid at the later of that and the time it was heard, so it is still kept long enough.

The chore forgets in batches. The core's forgetting forgets at most the number it is given, oldest first, in one short transaction. The chore asks for `TOMBSTONES_EACH_BATCH` at a time, until a batch comes back with fewer than that. So a large backlog never blocks a feature's store for long, but it is still cleared in one run. An example of such a backlog is a whole project deleted a month ago.

**What is not a plain tombstone stays apart.** A table that keeps a version or more than a time, such as `disbanded_projects` or a `gone_at` row, stays in its feature.

**The table has its own migration ledger**, `_sqlx_migrations_tombstones`, set up by `postgres::migrations()` and `sqlite::migrations()` beside the feature's own. The tombstones keep their time as microseconds since the Unix epoch. There are implementations in memory, on PostgreSQL and on SQLite, and all three must pass one conformance suite.

**Personal data:** none. A tombstone keeps only a kind, an id and a time.
