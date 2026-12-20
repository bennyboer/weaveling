# accounts-support

The names accounts signed up with, as a feature heard them from the accounts.

Some features name an account: feedback names whoever gave it, readings whoever made a copy, and guests whoever shares a link. Each such feature keeps its own copy of the names in its own database. It builds that copy from the events of the accounts feature. It does not ask the accounts feature on every request. So at runtime it depends on no other feature. The price is that it learns of a new name a few milliseconds after the sign-up.

**`AccountNameCatalog` is the port.** It is written in the caller's [transaction](../transacting/README.md), when a feature's listener receives a message. It is read on its own, outside any transaction.

- `remember_name(account, name)`: keeps the name an account signed up with, unless the account is deleted.
- `forget_name(account, at)`: forgets a deleted account's name, and lays a tombstone at `at`.
- These are answered by `names_of(accounts)`, the names of those accounts whose name is kept, and `name_of(account)` for one account.

**A deleted account leaves a tombstone.** So a sign-up that arrives after the deletion, late or twice, does not bring the name back. `forget_tombstones_laid_before(before, at_most)` deletes old tombstones, the oldest first. Each feature's tombstone chore calls it once no late message can arrive any more.

For example, a feature's listener of the accounts keeps a name in its own transaction, and the feature later names the accounts it shows:

```rust
feedback
    .remember_account_name(Some(transaction), &account, &personal.name)
    .await?;

let names = names.names_of(&givers).await?;
```

**The listeners pass what they hear to the core through `HearsAccountNames`** (`remember_account_name`, `forget_account_name`). A core does not write these itself. It implements `KeepsAccountNames` instead, which hands over where it keeps the names (`kept_names()`) and its transactions (`transactions()`). The blanket implementation then hears every name in the same way, as `access`'s `KeepsAccess` does for who may do what.

**The library knows no feature's contract.** Each feature's listener reads the accounts' events itself. The feedback feature's listener also does more once an account is deleted, so the listeners stay in the features.

**Each feature creates the tables in its own database.** This works like [`access`](../access/README.md): it is a shared mechanism, not shared data. The tables are `account_names` and `account_name_tombstones`. They have their own migration ledger, `_sqlx_migrations_account_names`, set up by `postgres::migrations()` and `sqlite::migrations()` beside the feature's own. The tombstones keep their time as microseconds since the Unix epoch. There are implementations in memory, on PostgreSQL and on SQLite, and all three must pass one conformance suite. Updates are written in the caller's transaction. Questions are read on the feature's own pool.
