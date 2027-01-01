# outline-support

What a feature keeps of the works' outlines, as it heard it from the outline: each work's sections in reading order, how deep each is nested, their titles where the feature reads them, and the scenes attached to each.

Several features need to know a work's outline without owning it. Readings needs the sections, their titles and their scenes, to put the live work together and make reading copies. Comments needs the sections and their scenes, to narrow comments to a section and everything within it. Each feature keeps its own copy in its own database, built from the outline's `state.outline.changed`, as [readings-support](../readings-support/README.md) does for reading copies.

**The library shares the lifecycle, and a feature picks the parts.** This is decided in [ARCHITECTURE](../../ARCHITECTURE.md#a-support-library-shares-the-lifecycle-a-feature-picks-the-parts--decided). Every feature keeps what it heard in the same way: it keeps the newest outline it heard, it keeps nothing of an outline forgotten, and it forgets old tombstones later. The section titles are the one part: a feature that does not read them leaves them out, so nothing the author wrote is kept where it is not read. *Introduced 2027-01-01, decided with the user, when comments began keeping outlines beside readings and the two copies had already drifted apart.*

- **`KnownOutlines` is how an outline is written and read.** It is written in the caller's [transaction](../transactions/README.md), when a feature's listener receives a message.
  - `remember(transaction, project, sections, version)` keeps a work's sections at the outline's version. An older version than the one kept, or the same one, changes nothing, so an outline heard late does not undo a newer one. It returns whether it kept them.
  - `forget(transaction, project, at)` forgets a work's outline and lays a tombstone at `at`, so nothing heard of it later is kept again. A tombstone laid already keeps its first time.
  - `sections_of(within, project)` gives the work's sections in reading order, none where no outline was heard or it was forgotten. It takes the caller's transaction if it has one, so it sees what that transaction wrote.
- **`nested(told)` works out how deep each section lies.** The outline tells each section under its parent (`ToldSection`); the library keeps how deep it lies instead (`OutlinedSection`). A section whose parent is not among those before it is taken for one at the top.

**Works and sections are named by their ids as plain strings.** Each feature wraps what the library answers in its own links.

**The library knows no feature's contract.** Each feature's listener reads the outline's messages itself, and calls its core, which nests the sections and keeps them. An outline told discarded is forgotten.

**Each feature creates the table in its own database.** The table is `known_outlines (project, sections, version)`, the sections as JSON. It has its own migration ledger, `_sqlx_migrations_known_outlines`, set up by `postgres::migrations()` and `sqlite::migrations()` beside the feature's own. The tombstones are laid in the feature's shared [tombstones](../tombstones/README.md) table, of the kind `outline`, so the feature runs the tombstones' migrations too. There are implementations in memory, on PostgreSQL and on SQLite, and all three must pass one conformance suite. On PostgreSQL, an outline forgotten while one is being kept is never left kept.

**Personal data:** the section titles, only where a feature keeps them. **Cleaned up:** each feature's listener of the outline forgets a work once its outline is discarded; readings forgets it also when the project is deleted. Each feature's tombstones chore forgets the old tombstones later.
