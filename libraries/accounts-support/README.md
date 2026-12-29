# accounts-support

What a feature keeps of the accounts, as it heard it from them: the name an account signed up with, the address it is reached at, and the language it speaks.

Some features need to know something about an account. Feedback names whoever gave it, and readings whoever made a copy. Notifications mail an account in its language, and invitations show whom a link was sent to. Each such feature keeps its own copy in its own database. It builds that copy from the events of the accounts feature. It does not ask the accounts feature on every request. So at runtime it depends on no other feature. The price is that it learns of a change a few milliseconds after it happened.

**The library shares the lifecycle, and a feature picks the parts.** This is decided in [ARCHITECTURE](../../ARCHITECTURE.md#a-support-library-shares-the-lifecycle-a-feature-picks-the-parts--decided). Every feature keeps what it heard in the same way: it keeps nothing of a deleted account, it keeps the newest it heard, and it forgets old tombstones later. But not every feature needs every part.

- **`KnownAccounts` is how the parts are written.** It is written in the caller's [transaction](../transactions/README.md), when a feature's listener receives a message.
  - `remember_name(account, name)`, `remember_address(account, address)` and `remember_language(account, language, version)` each keep one part, unless the account is forgotten.
  - An address belongs to one account at a time. So another account kept with the same address loses it.
  - A language is kept only if it is newer than the one kept.
  - `forget(account, at)` forgets everything of a deleted account, and lays a tombstone at `at` among the feature's own [tombstones](../tombstones/README.md), of the kind `account` (`TOMBSTONE_KIND`).
- **Each part is read through a trait of its own**, with the part's own types:
  - `AccountNames`: `names_of(accounts)` and `name_of(account)`.
  - `AccountAddresses`: `address_of(account)` and `account_at(address)`.
  - `AccountLanguages`: `language_of(account)`.
  - `AccountPeople`: `people(accounts)`, those with both a name and an address, for a feature that needs both.
  - A feature's core asks only for the traits it reads, bundled in a struct of its own, `AccountParts`, with `KnownAccounts` as `kept`. A read takes the caller's transaction if it has one, so it sees what that transaction wrote.

**A deleted account leaves a tombstone.** So a message that arrives after the deletion, late or twice, brings back no part of it, and takes no address from whoever has it now. `deleted_among(within, accounts)` tells which of the accounts asked were deleted, while their tombstones last, so a feature can refuse what a late message would do for one. Old tombstones are forgotten by the feature's tombstone chore, with all of the feature's own, through `Tombstones::forget_laid_before`.

**The listeners pass what they hear to the core through `HearsAccountNames`** (`remember_account_name`, `forget_account_name`). A core does not write these itself. It implements `KeepsAccountNames` instead, which hands over how it keeps the accounts (`kept_accounts()`) and its transactions (`transactions()`). The blanket implementation then hears every name in the same way, as `access`'s `KeepsAccess` does for who may do what. Readings, feedback and guests hear names this way; notifications, members and invitations hear more parts and write them through their own cores.

**The code is split by side:** `keeping.rs` holds `KnownAccounts`, `parts.rs` the read parts and `Person`, `error.rs` `AccountsError`.

**The library knows no feature's contract.** Each feature's listener reads the accounts' events itself.

**Each feature creates the tables in its own database.** This works like [`access`](../access/README.md): it is a shared mechanism, not shared data. The table is `account_people`, one row per account with a column per part. A part a feature does not hear stays empty. It has its own migration ledger, `_sqlx_migrations_account_people`, set up by `postgres::migrations()` and `sqlite::migrations()` beside the feature's own. The tombstones lie in the feature's `tombstones` table, which the feature lays with the tombstones' own migrations. In memory, `InMemoryAccountPeople::new(tombstones)` takes the feature's `InMemoryTombstones`. There are implementations in memory, on PostgreSQL and on SQLite, and all three must pass one conformance suite. Updates are written in the caller's transaction.
