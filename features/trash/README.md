# trash

This feature lists what lies in each project's trash: the scenes and ideas deleted in the last thirty days. *T7, decided with the user on 2026-12-29.*

It owns nothing in the trash and takes no command. It is a read model only. Each owning feature keeps its own trash with [`trash-keeping`](../../libraries/trash-keeping/README.md), and restores and purges through its own routes: `POST /ideas/{id}/restore` and `/purge`, `POST /scenes/{id}/restore` and `/purge`. The client calls those directly.

- **`list-the-trash`** receives `idea.trashed`, `idea.restored` and `idea.deleted`, `scene.trashed`, `scene.restored` and `scene.deleted`, and `comment.trashed`, `comment.restored`, `comment.deleted` and `comment.erased`. A trashing lists the thing with the title it had, the account that deleted it if an account did, when, and until when, and for any thing whether it is private, how many things went with it, and where it lay. A comment lay in its reading copy, a reply in the comment it answers, and its replies went with it. A restoring takes it off the list. A deletion forgets it, and so does a comment erased as its writer left, since its title holds their words. A private thing, such as a comment its writer alone saw, is listed only to whoever deleted it.
- `GET /trash?project=…` returns the things in a project's trash, the newest first. The trash page shows them, and the link to the page tells whether there are any.

**Two lists in one, and two kinds of thing.** A scene and an idea are keyed by their kind and id together. So neither feature needs to know the other's ids.

**The version tells which came last.** Each message carries the thing's version: an idea's event version, a scene's change version. The list keeps a thing restored, without its title or who deleted it, only to remember that version. So a trashing told late, after the restoring, cannot list it again. A thing deleted again later is listed anew, with a newer version.

**A thing deleted for good stays gone.** It is forgotten, and a tombstone of its kind, `scene` or `idea`, is laid in the feature's `tombstones` table, from the [tombstones](../../libraries/tombstones/README.md) library. So a trashing that arrives late, or is retried, does not bring it back. The chore `forget-old-trash-tombstones` deletes old tombstones in batches.

**A deleted project's trash goes with its things.** The feature does not hear project deletions. When a project is deleted, the ideas feature deletes each idea and the scenes feature deletes each scene. Each of those messages forgets the thing here too.

**Who deleted it is an account id.** The list keeps the account, not a name. The client shows the name it knows from the project's members. A thing deleted without accounts, or by someone who left, shows no name.

**A project's trash is there only for its owners and authors.** They are the ones who can restore or purge what lies in it. Listing asks the [`Authorizer`](../../libraries/authorizing) for `Write`. A reader gets a 403 `not-an-author`. The list comes in pages of at most `PAGE` things, the newest first; a page that is full tells in `next` where the following one starts, to be passed back as `after`. Someone who may not read the project gets a 404, the same as for a project that is not there. Who may read is kept by the feature itself through [`access`](../../libraries/access/README.md): `trash-remember-roles` and `trash-remember-standing` receive their messages through the inbox.

**Heard once.** `list-the-trash` is a `KeptHandler` run through [`inbox::Inboxed`](../../libraries/inbox/README.md). The change and the record of having received the message commit together. The chore `forget-old-trash-hearings` deletes old records.

**Crates:** `core` (`TrashCore`, the list port) · `contract` · `adapters/catalog` (in memory, PostgreSQL and SQLite) · `adapters/messaging` (the listeners) · `adapters/rest` · `wiring` · `tests`.
