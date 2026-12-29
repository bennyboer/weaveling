# access

Who may do what, based on the events a feature has received so far.

Some features need to know whether someone may read or change a project, or whether someone is an operator of the instance. Each such feature keeps its own copy of the answer in its own database. It builds that copy from the events of the members, projects and accounts features. It does not ask one central feature on every request. So at runtime it depends on none of those features. The price is that it learns of a change a few milliseconds after the change is made.

**`KnownAccess` is the port.** It is written in the caller's [transaction](../transactions/README.md), when a feature's listener receives a message. It is read on its own, outside any transaction.

- `remember_role(project, account, version, role, at)`: stores an account's `Role` in a project: `Owner`, `Author` or `Reader`. With no role, it stores that the account is no longer a member. It also keeps the highest version the account left at, even when that leaving is heard late, after the account joined again. `Role::permits(act)` says which acts each role allows.
- `remember_disbanded(project, version, at)`: stores that the project's members were disbanded, because the project was deleted. From then on nobody is a member of it, whatever messages about it arrive later.
- `remember_trash(project, version, in_the_trash)`: stores whether the project is in the trash. A project just started is stored as out of the trash, so the catalog has heard of it from then on.
- `remember_operator(account, version, operator, at)`: stores whether the account is an operator of the instance.
- These are answered by `role_of`, `membership_version_of` (the version a membership was last told at), `leaving_version_of` (the highest version an account left at, while its role is kept), `is_in_the_trash`, `is_heard_of` (started or put in the trash, and not disbanded), `projects_of` (projects that are neither disbanded nor in the trash), `share_a_project`, `operates`, `owners_of` and `members_of`. `owners_of` returns a project's owners by id, and `members_of` its members, whatever their role. Both return none once the project is disbanded.

**Every message carries the version of the thing it is about.** That thing is the project's members, the project, or the account. The newest version wins. This matters because a refused message may be retried after newer ones were already handled. So a message that arrives late, or arrives twice, changes nothing.

Some things end: a membership, an account's operator role, a project that was disbanded. Each of these stays as a tombstone that records when it ended. So an older message that arrives afterwards does not bring it back. `forget_tombstones_laid_before(before, at_most)` deletes old tombstones. Each feature's tombstone chore calls it once no late message can arrive any more.

For example, a feature's listener stores a new role in its own transaction, and a request is then checked through the `Authorizer` built on the catalog:

```rust
access
    .remember_role(&mut transaction, project, &account, version, Some(Role::Author), now)
    .await?;

if !authorizer.may(&agent, Act::Write, project).await? {
    return Err(BoardsError::NotAnAuthor);
}
```

**`AccessAuthorizer` is the `Authorizer` built on this catalog.** It answers the way the members feature itself would:

- The system may do everything.
- Someone who is not signed in may do nothing.
- An account may do what its role permits.
- In a project that is in the trash, an account may only restore it.
- An account can read the projects it is a member of.
- An account is an operator if the last message about it said so (`Authorizer::operates`).

**`AccessAuthorizer::telling_through(changes)` tells its changes through the `AccessChanges` given**, such as those `wiring` broadcasts to every instance, so a watch on any instance hears that its project's access changed.

**Without accounts, `AccessAuthorizer::without_accounts` answers instead.** The one person working there may do everything an owner may, but only in a project the feature has heard of (`is_heard_of`), and only restore it while it is in the trash. They read everything and are the operator. So a feature refuses to start an outline, a board or a scene in a project that was never started or was deleted, as it would for an account that is no member. In tests, `InMemoryAccess::having_heard_of(projects)` starts a catalog that has already heard of the projects the tests work in.

A feature's listener updates the catalog through `remember_role`, `remember_disbanded`, `remember_trash` and `remember_operator`, in the listener's transaction. Once that transaction is committed, everyone who follows the project live is notified that its access changed. So a live socket closes for someone who is no longer allowed. `share_a_project` answers whether two accounts are both members of some project. The assets feature asks this before it shows one account's own assets to another account.

**The library lays out the listeners that fill it,** each as a macro. It depends on the contracts of members, projects and accounts for the events they hear, and brings them along, so a feature using a listener needs none of those contracts for it. A contract depends on nothing but `serde` and a few small libraries, so this keeps every library below the features' cores and adapters. *Until 2026-12-29 the macros lived in the contracts; moved here with the user, as a listener lives beside the store it fills.*

- `access::roles_listener!`
- `access::standing_listener!`, which hears a project started, trashed, restored and deleted: started and restored as out of the trash, deleted as disbanded
- `access::operators_listener!`

Each is one line in the feature's messaging crate. The line names the listener, the core, the listener's name, and the error to report when a message is refused. The listeners pass what they receive to the core through two traits that each core implements: `HearsAccess` (`remember_role`, `remember_disbanded`, `remember_trash`) and `HearsOperators` (`remember_operator`). So the compiler makes every feature handle these messages the same way. A core that keeps access implements `KeepsAccess` and gets `HearsAccess` with it. It may also undo what a member did when they leave, in `membership_ended`: this runs in the transaction that keeps the leaving, for every leaving heard, even one heard after the account joined again. It may also act once a project goes into the trash or out of it, in `trash_changed`, run in the transaction that keeps it: invitations tells those invited into the project there.

**Each feature creates the tables in its own database.** This works like [`belongings`](../belongings/README.md): it is a shared mechanism, not shared data. The tables are `access_roles`, `access_disbanded`, `access_trash` and `access_operators`. They have their own migration ledger, `_sqlx_migrations_access`. There are implementations in memory, on PostgreSQL and on SQLite, and all three must pass one conformance suite. Updates are written in the caller's transaction. Questions are read on the feature's own pool, so the `Authorizer` built on it can answer without a transaction.
