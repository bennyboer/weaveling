# readings-support

What a feature keeps of the reading copies, as it heard it from the readings: the project a copy is of, until when it is open, its name, and which copies were deleted.

Several features need to know something about a reading copy they do not own. Guests need its project, until when it is open and its name, to invite readers and name it in their mails. Feedback needs its project and until when it is open, to take feedback only while it is open and to drop the drafts once it closes. Assets need until when it is open, to keep the images it shows. Each feature keeps its own copy in its own database, built from the events of the readings, as [projects-support](../projects-support/README.md) does for projects.

**The library shares the lifecycle, and a feature picks the parts.** This is decided in [ARCHITECTURE](../../ARCHITECTURE.md#a-support-library-shares-the-lifecycle-a-feature-picks-the-parts--decided). Every feature keeps what it heard in the same way: it keeps nothing of a deleted copy, it keeps the newest it heard, and it forgets old tombstones later. What only one feature needs, such as feedback's drafts dropped, stays in that feature's own tables.

- **`KnownReadingCopies` is how the parts are written.** It is written in the caller's [transaction](../transactions/README.md), when a feature's listener receives a message.
  - `remember_opening(copy, project, open_until, version)` keeps until when a copy is open, none if it is open with no end. A copy's making and each extension tell it.
  - `remember_name(copy, project, name, version)` keeps the name it goes by. A copy's making and each renaming tell it.
  - Every message about a copy tells its project, so each write carries it.
  - Each part keeps the version of the copy it was heard at. A part older than the one kept changes nothing, so an extension or a renaming heard late does not undo a newer one. Each part is kept unless the copy is forgotten.
  - `forget(copy, at)` forgets everything of a deleted copy, and lays a tombstone at `at`. A tombstone laid already keeps its first time.
  - `deleted_among(within, copies)` and `is_deleted(within, copy)` tell which copies were deleted, while their tombstones last.
- **Each part is read through a trait of its own:**
  - `ReadingCopyOpenings`: `openings_of(within, copies)` and `opening_of(within, copy)` give each copy's `Opening`, its project and until when it is open. A copy whose name alone was heard has no opening yet. `closed_before(within, before)` lists the copies that closed before a time, the earliest closed first.
  - `ReadingCopyNames`: `names_of(within, copies)` and `name_of(within, copy)`.
  - A read takes the caller's transaction if it has one, so it sees what that transaction wrote.

**Copies and projects are named by their ids as plain strings.** Each feature wraps what the library answers in its own links.

**The listeners pass what they hear to the core through `HearsReadingCopies`** (`remember_reading_copy_opening`, `remember_reading_copy_name`, `forget_reading_copy`). A core does not write these itself. It implements `KeepsReadingCopies` instead, which hands over how it keeps the copies (`kept_reading_copies()`), its transactions (`transactions()`) and its clock (`clock()`). A deletion lays its tombstone at the time it happened, or when it is heard if that is later. Where a deletion does more, such as deleting the feature's own invitations to the copy, the core calls `kept_reading_copies().forget(...)` in the transaction of that sweep.

**The code is split by side:** `keeping.rs` holds `KnownReadingCopies`, `parts.rs` the read parts, `hearing.rs` the hearing, `error.rs` `ReadingCopiesError`.

**The library knows no feature's contract.** Each feature's listener reads the readings' events itself.

**Each feature creates the table in its own database.** The table is `known_reading_copies`, one row per copy with its project and a column per part with its version. A part a feature does not hear stays empty. It has its own migration ledger, `_sqlx_migrations_known_reading_copies`, set up by `postgres::migrations()` and `sqlite::migrations()` beside the feature's own. The tombstones are laid in the feature's shared [tombstones](../tombstones/README.md) table, of the kind `reading-copy`, so the feature runs the tombstones' migrations too. Moments are kept as microseconds since the Unix epoch. There are implementations in memory, on PostgreSQL and on SQLite, and all three must pass one conformance suite. On PostgreSQL, a deletion and a part written at the same time do not both commit, so a part is never kept for a deleted copy.

**Personal data:** `known_reading_copies` keeps the names writers gave their copies. The tombstones keep only ids and times.
