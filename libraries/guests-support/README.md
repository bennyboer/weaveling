# guests-support

Who was let in to which subject from outside its project, based on the events a feature has received so far.

A guest reads one subject, such as a reading copy, and comments on it, without being a member of its project. Some features need to know whether someone may see a subject as a guest. Each such feature keeps its own copy of the answer in its own database, as with [access](../access/README.md). So at runtime it depends on no other feature, and learns of a change a few milliseconds after it is made.

A guest is either someone without an account (`Agent::Guest`), or an account outside the project that joined as itself (`Agent::Account`). Nobody else is let in as a guest. A subject (`Subject`) is named by its kind and its id, kept apart as the guest's are, such as `reading_copy` and the copy's id.

**`KnownGuestAccess` is the port.** It is written in the caller's [transaction](../transactions/README.md), when a feature's listener receives a message. It is read on its own, outside any transaction.

- `let_in(guest, subject, version, told_at)` and `shut_out(guest, subject, version, told_at)`: let a guest in to a subject, as they join or are let back in, and out again, as they are shut out, each as of the version of the guest that told it and the time it was told. The newest word holds whatever order the words come in, and a guest shut out is kept so, so a late letting in does not bring them back.
- `forget_guest(guest, subject, at)`: forgets a guest on a subject, as the guests forgot them with the invitation they joined through, and lays a tombstone telling when. A word told before brings them back nowhere; one told after does, as an account that joins the same subject again is the same guest again. Forgotten again, the tombstone tells the later time. *Since G8f2, 2026-12-07.*
- `subject_gone(subject, at)`: forgets everyone let in to a subject that is gone, and lays a tombstone among the feature's own [tombstones](../tombstones/README.md). A guest heard of afterwards is let in nowhere, so a late message brings nobody back. The tombstone's kind is the subject's kind behind `guest-access:` (`TOMBSTONE_KIND_PREFIX`), as in `guest-access:reading_copy`. So it never meets a tombstone the feature lays for the subject itself.
- `forget_guest_tombstones_laid_before(before, at_most)`: deletes old tombstones of guests forgotten, at most so many, once no late message about them can arrive any more. They stay in `guest_access_forgotten`, as they keep a guest and a time that moves on. The tombstones of subjects gone are forgotten with the feature's own, through `Tombstones::forget_laid_before`.
- These are answered by `lets_in(guest, subject)` and `subjects_of(guest)`. A guest without an account is let in to one subject; an account may be let in to several.

**`HearsGuestAccess` is what a feature's core implements** to hear who was let in, so every feature hears it the same way. `guest_access_listener!(Listener, Core, "name")` lays out the listener that calls it, in one line of the feature's messaging crate. It hears the guests' contract, which this library depends on and brings along. *Moved here from the contract with the user 2026-12-29.* The subject being gone is told by the feature that holds the subject, so each feature calls `subject_gone` from its own listener for that.

The catalog comes in memory (`InMemoryGuestAccess::new(tombstones)`, with the feature's `InMemoryTombstones`), on PostgreSQL (`PostgresGuestAccess`, feature `postgres`) and on SQLite (`SqliteGuestAccess`, feature `sqlite`), each with its own migrations and ledger, and one conformance suite for all three. The feature lays its `tombstones` table beside them with the tombstones' own migrations.
