# projects-support

What a feature keeps of the projects, as it heard it from them: the name a project goes by, whether it is in the trash, and which projects were deleted.

Many features need to know something about a project they do not own. Guests, invitations, notifications, blocks and assets show its name. Members and accounts need to know whether it is in the trash. A feature with [`access`](../access/README.md) reads that from there instead, as access keeps it for its own rules; so invitations keeps no trash here. Boards, ideas, outline, scenes and appearances only need to know that it was deleted, so a message heard late creates nothing for it. Each feature keeps its own copy in its own database, built from the events of the projects feature, as [accounts-support](../accounts-support/README.md) does for accounts.

**The library shares the lifecycle, and a feature picks the parts.** This is decided in [ARCHITECTURE](../../ARCHITECTURE.md#a-support-library-shares-the-lifecycle-a-feature-picks-the-parts--decided). Every feature keeps what it heard in the same way: it keeps nothing of a deleted project, it keeps the newest it heard, and it forgets old tombstones later. A feature that needs no part still lays the tombstone through this library.

- **`KnownProjects` is how the parts are written.** It is written in the caller's [transaction](../transactions/README.md), when a feature's listener receives a message.
  - `remember_name(project, name, version)` and `remember_trash(project, in_the_trash, version)` each keep one part, unless the project is forgotten.
  - Each part keeps the version of the project it was heard at. A part older than the one kept changes nothing, so a rename or a trashing heard late does not undo a newer one.
  - `forget(project, at)` forgets everything of a deleted project, and lays a tombstone at `at` among the feature's own [tombstones](../tombstones/README.md), of the kind `project` (`TOMBSTONE_KIND`). A tombstone laid already keeps its first time.
  - `deleted_among(within, projects)` and `is_deleted(within, project)` tell which projects were deleted, while their tombstones last.
  - Old tombstones are forgotten by the feature's tombstone chore, with all of the feature's own, through `Tombstones::forget_laid_before`.
- **Each part is read through a trait of its own:**
  - `ProjectNames`: `names_of(within, projects)` and `name_of(within, project)`.
  - `ProjectTrash`: `in_the_trash_among(within, projects)` and `is_in_the_trash(within, project)`. A project never heard of is not in the trash.
  - A feature's core asks only for the traits it reads, bundled in a struct of its own, `ProjectParts`, with `KnownProjects` as `kept`. A read takes the caller's transaction if it has one, so it sees what that transaction wrote.

**Projects are named by their id as a plain string.** Each feature has its own `ProjectLink`, and wraps what the library answers in it.

**The listeners pass what they hear to the core through `HearsProjects`** (`remember_project_name`, `remember_project_trash`, `forget_project`). A core does not write these itself. It implements `KeepsProjects` instead, which hands over how it keeps the projects (`kept_projects()`) and its transactions (`transactions()`). Where a deletion does more, such as sweeping the feature's own data, the core calls `kept_projects().forget(...)` in the transaction of that sweep.

**A copy is rebuilt by the projects telling every project again** (*rebuilds, 2026-12-30*). A feature declares its copy as a `ProjectCopy`: its own name, such as `guest-project-names`, the listeners that keep it, its shape, and in `CopyRebuilders` the names of the chore and the two listeners that rebuild it, such as `rebuild-guests-lists`, `start-guests-rebuilds` and `finish-guests-rebuilds`. `ProjectCopy::rebuilt(feature, keeping)` builds them as [`RebuildLists`](../rebuilds-support/README.md) with the copy, and the feature wires the three of `RebuiltCopy`. A feature that also rebuilds lists of its own hands them to `ProjectCopy::rebuilt_with(feature, lists, keeping)` instead, so one chore and one start listener cover the copy and its lists. Assets, blocks, guests, invitations and notifications copy the names. Members and accounts copy the trash. Its owner is `projects` (`OWNER`), and the list it waits for is `project-restatement` (`RESTATEMENT`). Once that runs, the projects send `state.project.restated` for every project they hold. The listeners that keep the copy hear it too. A project still kept is remembered at the version told, like a rename or a trashing. A deleted one is forgotten, like a deletion. So a restated project changes nothing a newer message already kept.

**The code is split by side:** `keeping.rs` holds `KnownProjects`, `parts.rs` the read parts, `hearing.rs` the hearing, `copy.rs` the copy that is rebuilt, `error.rs` `ProjectsError`.

**The library knows no feature's contract.** Each feature's listener reads the projects' events itself.

**Each feature creates the table in its own database.** The table is `known_projects`, one row per project with a column per part and its version. A part a feature does not hear stays empty. It has its own migration ledger, `_sqlx_migrations_known_projects`, set up by `postgres::migrations()` and `sqlite::migrations()` beside the feature's own. The tombstones lie in the feature's `tombstones` table, which the feature lays with `tombstones::postgres::migrations()` or `tombstones::sqlite::migrations()`. A feature's own queries may join `tombstones` with `kind = 'project'`, as notifications does to hide the notices of a deleted project. In memory, `InMemoryKnownProjects::new(tombstones)` takes the feature's `InMemoryTombstones`. There are implementations in memory, on PostgreSQL and on SQLite, and all three must pass one conformance suite. On PostgreSQL, a deletion and a part written at the same time do not both commit, so a part is never kept for a deleted project.

**Personal data:** `known_projects` keeps the names of projects. The tombstones keep only ids and times.
