# blocks-support

A copy of the blocks, as a feature heard them from the blocks feature.

Some features keep from someone what they blocked: invitations lists no invitation into a project an account blocks, and notifications neither notes nor mails what a project invites someone to or shares with them once they block it, nor mails an address that stopped mail from the instance; guests mails no guest's own link on joining to an address that stopped mail from the instance. Each such feature keeps its own copy of the blocks in its own database, built from the events of the blocks feature, so at runtime it asks no other feature.

**`KnownBlocks` is the port.** It is written in the caller's [transaction](../transactions/README.md), when a feature's listener receives a message. It is read on its own, outside any transaction.

- `remember_blocked(id, block, version)`: keeps the block active, as of its version, unless it was forgotten.
- `remember_lifted(id, version)`: keeps it lifted, as of its version, even before what it blocks is heard of.
- `forget(id, at)`: lets go of a forgotten block, and lays a tombstone by its id at `at` among the feature's own [tombstones](../tombstones/README.md), of the kind `block` (`TOMBSTONE_KIND`).
- `is_blocked(block)` answers whether such a block is active now.

A `Block` says who blocks (`BlockedBy`: an account, or an address by its digest, never the address), what (`BlockedSubject`: a project, or the instance) and from what (`BlockedFrom`: inviting or mailing). A version older than the one kept changes nothing, so a message heard late or twice leaves the block as it is.

**A forgotten block leaves a tombstone.** So nothing heard of it late brings it back. Old tombstones are forgotten by the feature's tombstone chore, with all of the feature's own, through `Tombstones::forget_laid_before`.

**The listeners pass what they hear to the core through `HearsBlocks`** (`remember_blocked`, `remember_lifted`, `forget_block`). A core does not write these itself. It implements `KeepsBlocks` instead, which hands over where it keeps the blocks (`kept_blocks()`) and its transactions (`transactions()`). The blanket implementation then hears every block in the same way, as `account_names`'s `KeepsAccountNames` does for names.

**The library knows no feature's contract.** Each feature's listener reads the blocks' events itself and keeps only the blocks it needs: invitations leaves out every block by an address, and guests keeps only an address blocking every mail from the instance.

**Each feature creates the table in its own database.** The table is `kept_blocks`. It has its own migration ledger, `_sqlx_migrations_kept_blocks`, set up by `postgres::migrations()` and `sqlite::migrations()` beside the feature's own. The tombstones lie in the feature's `tombstones` table, which the feature lays with the tombstones' own migrations. In memory, `InMemoryKnownBlocks::new(tombstones)` takes the feature's `InMemoryTombstones`. There are implementations in memory, on PostgreSQL and on SQLite, and all three pass one conformance suite.
