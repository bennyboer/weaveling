# Conventions

This file describes how the code in this repository is written. The goal is that a reviewer never has to explain the same thing twice. [ARCHITECTURE.md](./ARCHITECTURE.md) says what the parts are and why they exist. This file says how they are spelled.

## Naming

### The register depends on the layer

Weaveling's domain language is chosen on purpose. For example, an idea is *captured*, a project is *started*, and an outline *attaches* a scene to a section. That language belongs in the domain: in aggregates, commands, events, errors, and in the service methods that an author's actions map onto. So `capture`, `retitle` and `discard` are right there. `create`, `update` and `delete` would be worse.

**Below the domain, that language is the wrong register.** Adapters, wiring and libraries are plumbing. Plumbing needs a plain technical name that says what the thing produces or does. An evocative name there adds no meaning. It only hides the type.

| Layer | Register | Example |
| --- | --- | --- |
| `core` — aggregate, command, event, error, service | The domain's own words | `IdeaCommand::Capture`, `ProjectEvent::Started` |
| `adapters/*`, `wiring`, `libraries/*` | Plain and technical | `to_dto`, `to_response`, `CatalogueProjectsListener` |
| Test function names | A sentence that states the claim | `a_notification_delivers_long_before_the_next_poll_would` |
| Test helpers | Read well at the call site, and start with an article | `a_title()`, `an_author()`, `at(1_000)` |

### A converter is named for what it returns

Name it `to_<thing>`. Do not name it for what the caller happens to do with the result. Do not name it with a participle that describes the result.

```rust
fn to_dto(summary: &ProjectSummary) -> ProjectDTO     // yes
fn to_response(status, id, standing) -> Response      // yes
fn to_summary(row: &PgRow) -> Result<ProjectSummary>  // yes
fn to_event_dto(event: &IdeaEvent) -> IdeaEventDTO     // yes — a publishing.rs's one converter

fn listed(summary: &ProjectSummary) -> ProjectDTO     // no — names the caller's use
fn reported(status, id, standing) -> Response         // no — veils what it produces
fn summarised(row: &PgRow) -> Result<ProjectSummary>  // no — participle for a conversion
fn body(event: &IdeaEvent) -> IdeaEventDTO             // no — names where the result goes
```

By convention, Rust uses the `to_*` names for methods. But these converters are free functions that get passed to `map`. There, `found.iter().map(to_dto)` reads exactly right.

**If two converters in one file both want the same name, that is a signal to keep only one.** `listed` existed only because `to_dto` was already taken by another converter next to it. That other converter was used only once. Inlining it freed the name. After that, each adapter had exactly one converter.

### A method that changes something is named for what it does

A method that writes, deletes, sends or forgets is named by a verb phrase in the imperative. That phrase says what it does.

```rust
async fn forget_invitation(&self, invitation: &GuestInvitationId)      // yes
async fn forget_known_project_guest(&self, known: &KnownProjectGuestId) // yes

async fn invitation_forgotten(&self, invitation: &GuestInvitationId)   // no — reads like an event
async fn known_forgotten(&self, known: &KnownProjectGuestId)           // no — reads like a value
```

A past participle reads like something that happened, or like a value it hands back. A reader of `self.invitation_forgotten(id)` cannot tell whether it forgets the invitation, asks whether it was forgotten, or reacts to a message saying so. The participle stays for what it suits: an event (`ProjectEvent::Started`), and a method that only answers, named for what it answers (`known_subject`, `existing_invitation`, `password.digested()`). *Decided with the user 2026-12-13.*

### A type is named for what it is, spelled out

Do not use bare abstract nouns. `Publishing` was once the only bare word in an export list. The other names in that list were `UnreadableProjectEvent`, `CatalogueProjectsListener` and `ProjectSummary`. `Publishing` said less than `ProjectEventPublisher`, which became its new name.

The name shapes that every feature repeats:

- `<Thing>Catalog`, `<Thing>Summary`, `<Thing>CatalogProjector`
- `<Thing>Event`, `<Thing>Command`, `<Thing>Error`, `<Thing>EventDTO`, `Stored<Thing>Event`
- `Unreadable<Thing>Event`
- `<Things>Core` is the feature's only way in, and `<Things>Error` holds its errors. Examples: `ProjectsCore`, `ProjectsError`. Both are plural, like the feature. Use a name like `MembersCoreError` only where the aggregate's `<Thing>Error` already uses the plain name.
- `<Thing>Service` sits behind the core and is not exported.
- `InMemory<Thing>Catalog`, `Postgres<Thing>Catalog`
- `Known<Things>` for a copy of what another feature owns, see [below](#a-copy-of-what-another-feature-owns-is-knownthings)

In the client, a **`<Thing>Page`** is what a route mounts, and the one place a `#[component]` stays. It reads the address, puts the masthead above, and passes plain values down to the parts it shows. Examples: `BoardPage`, `IdeasPage`, `WritePage`. A page of a project's views lives in `app/`, in a file named after it. A page that belongs to one feature lives in that feature's folder, as `SignInPage` in `accounts/sign_in` and `SharedWithYouPage` in `guests`. Every page beyond the workspace and the ways in (signing in, an invitation, setting up) is mounted lazily, as a `LazyRoute` in `app/lazy.rs`, so the first download stays small. *Pages beside their feature since the client rework, 2026-12-19; the last eager page, the guest's reading view, made lazy 2026-12-20.*

Do not use names like `OneBoard` or `TheBoard`. An article says nothing about what a component is.

In the client, a part that does more than draw, as it asks, follows or changes things, is one `Copy` struct **named for the part itself**, without a `State` suffix: `FeedbackColumn`, `Note`. It is built once, by a constructor named for where or from what it is built, such as `FeedbackColumn::on_reading_copy(…)` or `Note::of(piece, column)`. The constructor sets up what the part asks for and follows. Its methods are named for what they answer or do, such as `drafts()`, `submit()` and `stop_writing()`, so no view sets its signals itself. It draws through `view(self) -> impl IntoView`, which only reads it and hands each sub-part to a short method named for that part, such as `your_actions()` or `thread()`. A value its closures need is held once in a `StoredValue`, not cloned for each closure. Sub-views take the part under its own name (`column`, `note`), not as `state`. Logic that needs no signals, such as which pieces a list shows, is a plain function with host tests. The part does not implement `IntoView` or `IntoRender`: a method costs nothing, works inside a tuple of children, and shows at the call site that a part is drawn. *Decided 2026-12-18 with the user, from the pilot on the feedback column.* The older `<Component>State` types were renamed so the same day: `WriteViewState` is the `WritingDesk`, `BoardViewState` the `OpenBoard`, `InspectorState` the `IdeaInspector` and `OutlineViewState` the `ProjectOutline`. A function a part draws itself with stays under about 60 lines, as `clippy::too_many_lines` holds it for the client.

When a part does several jobs, it is made of smaller parts, and each is named for its job. For example, the `WritingDesk` is made of `Structure`, `Walk` and `Beginnings`. The `Refused` that these parts report into is held above all of them, as `desk.problems`. Callers say which part they mean, as in `desk.walk.leave(…)`.

A part is named for what it shows, not for how it got its data. For example, the inspector is the same in both cases: when the idea came from the address, and when the inspector is docked on the board and the idea came from a selection.

Type names are singular and built on the aggregate's own name: `ProjectSummary` and `ProjectEventDTO`, not `ProjectsSummary`. The crate name is plural (`projects_messaging`). The types inside it are not.

A listener is named for what it does. Its name is a verb phrase that ends in **`Listener`**: `CatalogueProjectsListener`, `DeleteOnProjectDeletedListener`, `BroadcastChangesListener`. This way, the wiring reads as a list of what happens. It also makes a listener recognisable as a listener wherever it is used. Do not use a name like `ProjectCatalogProjector`. A role noun says what a thing is, not what it does. Two role nouns in a row say even less.

The core method a listener calls is named the same way, for what it does: `catalogue_known_project_guest`, `rename_known_guest_after`, `forget_reading_copy`. It is never named for the message it was called on, as `reading_copy_deleted` or `name_heard`. Several listeners may hear the same message, and their methods cannot all take its name. *Decided with the user 2026-12-13.*

**A listener's name is never changed.** What `named()` answers, as `catalogue-idea`, is the listener's queue: on NATS its durable consumer is named after it, and its inbox remembers by it what it heard. A listener renamed is a new listener, which hears only what comes after, while what the old one still held is lost with its consumer. A listener taken out is cleaned up by itself: once no instance pulls from its consumer any more, the next start removes it, with what it held. Should a rename be unavoidable, it takes two deployments: the first runs the new listener beside the old one, the new one inboxed, as it may hear what the old one handled already; a later one removes the old. *Decided with the user 2026-12-23.*

### A copy of what another feature owns is `Known<Things>`

A feature's own read model, over what the feature owns, is a `<Thing>Catalog`: `NoticeCatalog`, `MembershipCatalog`. A copy of what another feature owns, kept by listening to it, is named `Known<Things>`, plural, for what it copies. The name tells two things a `Catalog` does not: the feature does not own what it holds, so it only follows what it hears and never decides what is true about it; and whose things they are. This holds whether the feature keeps the copy itself, as blocks' `KnownProjects`, or through a support library, as `KnownBlocks`, `KnownGuestAccess`, `KnownAccess` and `KnownAccounts`. The field that holds it is named for the things: `accounts`, `projects`.

A support library that splits its copy into parts names each read part for what it reads, as `AccountNames` and `AccountAddresses` beside `KnownAccounts`, through which listeners remember and forget. A feature that asks for several parts bundles only those it reads in a struct of its own, `AccountParts`, held as `accounts`.

**Where a copy lives: the rule of two.** A copy lives in the one feature that keeps it. Once a second feature keeps the same copy, it moves to a library named for its owner, `{owner}-support`, as `accounts-support`, `blocks-support` and `guests-support`. The library keeps the port, its stores and its conformance suite. The listener that fills a copy is a macro that lives beside the store it fills, never in a contract: `access::roles_listener!` in `access`, `guests_support::guest_access_listener!` in `guests-support`. Such a library depends on the contracts its listeners hear and re-exports them, so a feature using a listener needs no contract for it. Where the store is generic, as `belongings`, the listener goes into the owner's support library, as `ideas_support::projects_of_ideas_listener!`. *Moved out of the contracts with the user 2026-12-29.* A copy that combines what several owners tell is named for what it answers, as `access` keeps roles, trash and operators. A feature that only reacts to events, keeping nothing, needs the contract alone. *Decided with the user 2026-12-23.*

Where the domain itself says "known", as the guests' known project guests, the owner keeps its `Catalog`, `KnownProjectGuestCatalog`, and the copy elsewhere is `KnownProjectGuests`. *Decided with the user 2026-12-22.*

### A reading copy is named in full

In identifiers a reading copy is always `reading_copy`, `ReadingCopy…`, `reading_copies`, never a bare `copy`: `ReadingCopyId`, `ReadingCopyLink`, `forget_reading_copy`. A bare `copy` reads as Rust's `Copy`, or as a copy of a DTO. This holds in every feature that speaks of them, not only in readings. Routes and texts may say less, as `/readings/copies` already lies under `readings`. *Decided with the user 2026-11-19.*

### No possessive in a name

A name never spells an English possessive as `_s_`. Write `follow_the_language_of_the_account` or `follow_the_accounts_language`, never `follow_the_account_s_language`; `the_name_of_a_project_…`, never `a_project_s_name_…`. The `_s_` reads as a stray letter, and no search for the word finds it. This holds for test names too. *Decided with the user 2026-12-13, swept 2026-12-20.*

### A library for one feature is named `<feature>-support`

A library that helps the other features use what one feature tells, keeping a copy of it with its port, its tables and the listeners' trait, is named for that feature with `-support`: `accounts-support` keeps the names accounts signed up with, `blocks-support` the blocks, `guests-support` whom a guest was let in to. A library that serves no one feature is named for what it does: `access`, `belongings`, `outline-tree`. *Decided with the user 2026-12-20.*

### A contract crate has three suffixes and no fourth

Everything in a `contract` crate crosses a process boundary. The suffix says in which direction:

- **`*Request`** — a REST body coming in: `CaptureIdeaRequest`, `OpenBoardRequest`.
- **`*Response`** — a REST body going out that is not a resource: `AddedSectionResponse`.
- **`*DTO`** — everything else on the wire: resources (`IdeaDTO`), value objects (`SpotDTO`), event payloads (`IdeaEventDTO`) and message payloads (`MoreToSweepDTO`).

`DTO` is mostly there for *disambiguation*. It tells names apart, as in `Idea`/`IdeaDTO` and `IdeaEvent`/`IdeaEventDTO`. But it also marks a wire shape when no domain type has the same name. The reason: one unmarked type among a dozen marked ones looks like an oversight, not like a decision.

**Use one suffix, never a pile of them.** `MoreToSweepMsgPayloadDTO` says *data crossing a boundary* three times. Also, an `Ideas` inside a type name stutters against the crate name `ideas_contract`. The rule is to spell out what a thing **is**. Do not stack up what it **is made of**.

### Reading something out of something else

Use `<thing>_in(<source>)` when a value is taken out of a message or an envelope: `project_in(message)`, `idea_in(message)`, `event_in(message)`, `published_in(message)`. This is different from `to_*`. `to_*` converts a whole value. `<thing>_in` picks one value out.

### Where participles do belong

Participles belong in predicates and states, not in conversions: `is_deleted`, `is_snapshot`, `is_publishable`, `Delivery::Kept`. A participle answers *what is true of this*. It never answers *what does this return*.

### A predicate about what may be is named for the possibility

A past participle names a state something has reached: `is_deleted` holds once it was deleted. A predicate that asks whether something **may** happen is not named so, as it would read as if it already had: `seen_by_guest` sounds like *the guest has seen it*, where it asks *may the guest see it*. Such a predicate is named for the possibility, with whom it is open to:

- an adjective that is a real word, followed by `to` and the party: `visible_to_guest(piece, guest)`, `open_to_guest(subject, guest)`;
- or `may_` and the act, as the `Authorizer` does: `may_read(agent, project)`, `may_not_read(agent, project)`.

Made-up adjectives such as `seeable` are left out; where no real one fits, `may_` and the act is used. *Agreed with the user 2026-12-05, in the feedback feature, after `seen_by_guest` was renamed `visible_to_guest`.*

### An assertion starts with `assert_`

A check that refuses an act goes into a method of its own, and its name starts with `assert_`, followed by what must hold: `assert_still_open(&known)`, `assert_owner_or_author_of_project(agent, &project, …)`, `assert_someone_may_join(at_most)`. It answers `Result<(), …>` and nothing else, so a public method reads as a list of what must be true before it acts. A method that looks something up and refuses when it is not there is not an assertion: it is named for what it hands back, as `known_subject(subject)` is. An assertion may count the try it checks against a throttle, as `assert_password_fits` and `assert_admitted` do, since counting is part of what decides whether the act may go on; it changes nothing else. *Agreed with the user 2026-12-18.* *Agreed with the user 2026-11-30, in the guests feature; the older guards are renamed in the sweep at the end of M18, feature by feature: feedback's `still_open_for_feedback` is `assert_still_open_for_feedback` since 2026-12-18.*

An aggregate's own refusals are the exception. The small checks its `decide` calls (`by_its_writer`, `not_a_reply`, `submitted` in feedback's `Piece`) keep the names the domain gives them, as they are the aggregate's rules, read in its own words. The rule is for the cores' and services' public methods. *Agreed with the user 2026-12-20.*

### An enum is named for the question its variants answer

An enum whose variants tell apart how something stands is named so that the type and a variant read together: `ReadAs::Reader` and `ReadAs::Guest` answer *as whom does the agent read this*. A name such as `Coming { AsReader, AsGuest }` says neither what is asked nor what is answered, and makes each variant repeat a word the type should have carried. *Agreed with the user 2026-12-05, in the feedback feature.*

### A name speaks without its doc comment

A method, a type or a column is understood from its name alone, at the call site, where no doc comment is shown. The doc comment adds what a name cannot hold, such as when or why; it never supplies what the name leaves out. So a lookup names whom it asks about and what it answers: `what_gone_writer_asked_for_comments(writer)`, not `with_comments_of(writer)`, whose doc alone said the writer is gone. A write names what it writes into: `lay_tombstone_of_writer`, not `lay_tombstone_of`. A longer name that reads right is better than a short one that needs its comment. *Agreed with the user 2026-12-23, in A4, after `left_behind_by` and then `with_comments_of` said nothing without their docs.*

### A qualifier must tell something

A word added to a name earns its place only if leaving it out would make the name mean something else. `readable_as_reader` adds nothing, as there is no other way to be readable that it rules out; what the check does is say whether the agent may read the projects asked for, so it is `assert_may_read_the_projects_asked`. *Agreed with the user 2026-12-05.*

### A negated check gets a name of its own

A condition that asks whether something does **not** hold is given a small method whose name says so, rather than a `!` in front of a call deep in an expression: `self.may_not_read(agent, project)` in place of `!self.authorizer.may(agent, Act::Read, project.as_str()).await?`. The `!` is easily overlooked inside a longer condition, and the name says why the condition is asked. *Agreed with the user 2026-12-05, in the feedback feature.*

### Name the mechanism, not the feeling

This is the same trap in a different shape. Here, a word is chosen because it evokes the right *idea*, not because it names what happens. Such a word reads well the first time. The second time, it tells a reader nothing.

- `Nudges` / `outbox.nudges()` was renamed to **`Notifications`** / `outbox.notifications()`. Both backends already call it notify: PostgreSQL has `pg_notify` and `LISTEN`, and tokio has `Notify`. So "nudge" was a third word for a thing that already had two good ones.
- `announce` was renamed to **`enqueue`**. The in-memory outbox already had `enqueue`, so the two were one operation with two names in one crate. What the operation does is put a row in a queue.

**Prose is the exception, and deliberately so.** A test name and an assertion message may keep the domain word. For example, "a refused append announces nothing" says what an outbox row *means* to a reader. `enqueue` says what the code *does*. Meaning goes in the prose, and mechanism goes in the code. The two may differ, as long as each stays in its own place.

## Comments

**There are almost none.** The code says what it does. The tests say what it is for. The one exception is an **assertion message**. It carries the *why*, which a reader could not work out from the code alone:

```rust
assert!(
    until(|| heard.how_many() == 1).await,
    "polling is five minutes away, so only the notification can have woken it"
);
```

An assertion message says why the expectation holds, or what breaks if it does not. It never restates the assertion in prose.

**The other exception is a `// TODO`, and every stopgap needs one.** Sometimes a slice leaves something unfinished on purpose, because a later slice will finish it. Then a `// TODO` goes at the spot where the next reader will run into it. It says:

- what is missing,
- why it is like this for now,
- and which slice replaces it.

```rust
// TODO 5b-2: project invitations keep no ticket yet, so an account is never declined for one; accounts will keep their tickets with the scope and decline for the instance alone
InvitationEventDTO::Issued { scope: ScopeDTO::Project { .. }, .. } => Ok(()),
```

The ROADMAP says the same in its notes. But a note in the ROADMAP is not read where the code is. A `// TODO` is removed in the slice it names.

**The third exception is a test's steps**, as in Spock. See [Tests](#tests).

**The fourth exception says what personal data is kept, and until when.** See [Every store says what it keeps and until when](#every-store-says-what-it-keeps-and-until-when).

**The fifth exception is a doc comment** (`///`, `//!`). It says what a type, a function or a module is for, or what it keeps, where its name cannot say all of it. It is written in plain English: short, simple sentences, as many lines as it needs, and no compressed or old-fashioned phrasing. Every public item of a core has one, and every store, as the next two sections ask.

## A feature speaks only of itself

**A feature's code never assumes what it cannot enforce.** Its doc comments, its names, its tests and their assertion messages say what the feature itself does and guarantees, and what it publishes as a fact of its own domain. They never say who listens, or what a listener does with it: another feature may listen to it today, or stop tomorrow, without the publishing feature changing a word, and a comment saying otherwise would quietly turn false.

```rust
/// The assets its contents show.
assets: BTreeSet<AssetLink>,
```

not

```rust
/// The assets its contents show, so whatever keeps assets keeps them while the copy shows them.
assets: BTreeSet<AssetLink>,
```

Naming where something comes *from* is fine: a feature listens to another feature's contract, so its listener may say what it hears, and what it does with it. Only the other direction is closed in code: nothing says where something goes. Prose may tell how the features fit together: a feature's README, the ROADMAP and ARCHITECTURE, and the client, which is built on all of them.

## Every store says what it keeps and until when

*Asked for by the user 2026-12-12, to stay GDPR compliant.* Everything that keeps data says so where it is defined, in a doc comment on the Rust type: each aggregate, and each port that keeps data, such as a catalog, a store of secrets or a store of files. A port's comment covers what it keeps on every backend, table by table where it has several, so the migrations stay as they are. The comment answers three questions:

- **What personal data it keeps**, such as names, addresses or what someone wrote. "None" is a valid answer.
- **Why it keeps it.**
- **When and how it is cleaned up**, naming the chore, the listener or the event that does it.

Most data is cleaned up by one of two flows, and a store says which ones reach it:

- **An account is deleted.** Every feature hears it and forgets or anonymises what that account left behind.
- **A project is deleted.** Every feature hears it and forgets what belongs to the project, keeping only a tombstone where it must.

Whatever neither flow reaches, such as data about an address or a guest, needs a chore of its own that forgets it after a while.

```rust
/// Whether an address gets mail from the instance.
/// Personal data: the address's digest, never the address itself.
/// Kept so that mail to an address stays stopped, and to show when it was stopped.
/// Cleaned up: neither deletion flow reaches an address, so `forget-old-unsubscriptions`
/// forgets one resubscribed long ago.
```

**Dead data is forgotten 90 days after it died.** *Decided with the user 2026-12-12.* Data is dead once it is deleted, discarded, ended or withdrawn, once an address resubscribed, once a guest was not active for 90 days, or once the account it names is deleted and swept. Then it is of no use to anyone, so nothing keeps it. Ninety days outlives the inbox's 31 days and every 30 days given to undo something, which stay as they are. A store forgets its dead data sooner where it can. One that needs longer says why in its note.

Nothing is kept for ever by default. A store that is never cleaned up says why. Something not cleaned up yet names the slice that will do it in a `// TODO`.

## The log holds no personal data

*Decided with the user 2026-12-20.* A log line or a log field never holds a name, an email address, a token or a code, nor a mail's body. An id is enough to find something again: a notice's, an account's, a message's. An error that is logged says so in its `Display` and in its `Debug`, as `mailing::Unsent` leaves out the address it was for. There are two exceptions, both named here:

- The `LoggingMailer` writes whole mails into the log. It is chosen only to try out an instance on one's own.
- The service writes the operator's setup code into the log once at start, while the instance has no operator yet (`services/instance/src/main.rs`). Whoever runs the instance reads it there to open `/setup`. It is good for nothing once an operator is set up. *Agreed with the user 2026-12-20.*

## Mail nobody asked for goes through notifications

**A feature mails someone directly only what that person asked for**, such as a code or their own link. Everything else, an invitation, a mention or any other word that someone else did something, is told to notifications, which mails it. Only there is a mail checked against the addresses that unsubscribed, and only there does it get the unsubscribe line and headers.

## Tests

- The test name is the claim, written as a sentence: `a_deleted_project_refuses_everything`, `a_batch_that_collides_halfway_writes_none_of_itself`.
- Every test, in Rust and in the browser, can be read through its steps alone, without its code. The steps are `// given: …`, `// when: …` and `// then: …`. Each step is followed by the code it describes. `// and: …` continues the step above it. A `then` may be followed by another `when` and `then`. A test that only checks something has a `then` alone. Where there is nothing to set up, it uses `expect:` instead. Each step is short and lower case. It says only what stays true of the behaviour for as long as that behaviour exists. It does not say how the behaviour is done today. It does not say which other feature the behaviour relies on, unless the claim is about that feature.

  ```rust
  // given: an accepted invitation
  let accepted = invited(&wired).await;
  // and: a withdrawn one
  let withdrawn = a_withdrawn_invitation(&wired).await;

  // when: a taking up of each is heard
  for id in [&accepted, &withdrawn] { /* … */ }

  // then: the accepted one is accepted once
  assert_eq!(events_of(&wired, &accepted).await.len(), 2);
  ```
- Helpers are named for the step they serve, so the code reads like its steps:
  - A `given` helper names the state it sets up (`an_open_invitation`, `a_project(&service, "Tapestry")`).
  - A `when` helper names the act (`hearing_it_taken_up`).
  - A `then` helper names what it reads back (`events_of`).

  Helpers that make a value start with an article, so call sites read as English: `an_author()`, `a_workbench()`.
- The assembled world of a test is a **`Wired`**, built by **`a_workbench()`**. This is true for the feature test wirings and for the library ones. Once a helper bundles more than a single value, it is a `Wired`. Do not invent a new name for it in each file.
- When two backends must share a behaviour, that behaviour gets a **conformance suite**. A conformance suite has three parts: free functions that take `&impl Trait`, a `Workbench` trait (`setup`/`store`/`cleanup`), and a `conformance_tests!` macro that each backend invokes. So there is one list of cases, and both implementations run it.
- If a guard is worth having, it is worth proving that it is load-bearing. Break the guard on purpose and watch the test fail.
- Browser tests run side by side, against one server: twelve at a time (four with accounts), or two at a time on CI. Each test works in a project of its own, with a name that no other test uses. A test never assumes it is alone. So it never counts all projects, and it never relies on what the server held before the test started.
- On a developer's machine, a failed browser test is run once more. If it passes the second time, it is reported as **flaky**, not as passed. Treat a flaky test as a finding. The retry exists because of Windows: Windows keeps the connections of a whole run open for minutes. So a run started right after another run can fail to load a page (`ERR_NO_BUFFER_SPACE`). CI never retries.
- A browser test that reloads the page must first wait for whatever the reload will read. The reason is that the client shows a change before the change is stored. Things to wait for:
  - the ideas catalog (`catalogued`, `uncatalogued`; `captureIdea` already waits for it),
  - a board change being saved (`boardSaves`),
  - a scene's prose reaching the server (poll its text).

  A missing wait shows up in local mode, because there the catalogs lag a moment behind.
- Browser tests run against a **fresh build**. Playwright starts `cargo leptos serve --split --project weaveling`. That command builds the client and the server before the server starts listening. So no test runs against an old client. If a mutation check passes within a second, that is the sign that it did not run against a fresh build. The tests' server runs at :3100, from `target/site-tests`. It is separate from a `cargo dev` at :3000. If an interrupted run left a server at :3100, that server is reused as it is. So stop it before you trust a run.

## Rust

- Import types instead of qualifying them. Write `use sqlx::postgres::PgListener;`, never `sqlx::postgres::PgListener` inline. The one exception is a one-off `std::time::Duration` next to a `time::Duration` that is already in scope. Traits, enums and constants are imported the same way.
- Call a free function through its module. Never import the function by itself. Examples: `use crate::speech;` and then `speech::said("sign-out")`, `eventpublishing::message_for(happened, body)`, `routing::get(handler)`, `use transactions::postgres;` and then `postgres::connection(transaction)`.
  - The path shows where the function lives.
  - Two functions with the same name need no alias. An example is a feature's `message_for` and the library's `message_for` that it wraps.
  - Sometimes the module's own name clashes with something else: with a crate of that name (`tokio::time` next to `time`), or with another module (`outbox::postgres` next to `crate::postgres`). Then the call uses the longer path.
  - This rule does not touch: associated functions (`Account::from_first`), which already carry their type; macros (`json!`); attributes; preludes that are meant to be glob-imported (`leptos::prelude::*`); and a test module's `use super::*`.
- Handle the special case first and return, rather than guarding the common path with a negation. Write `if let Agent::Guest(_) = agent { …; return …; }` and then the rest, not `if !matches!(agent, Agent::Guest(_)) { … }` around the common path with the special case left below it. *Agreed with the user 2026-12-05.*
- One arm for each pattern. Never split one pattern across several match arms by guards (`X if a => …`, `X if b => …`, `X => …`). Write one arm and decide inside it: the special cases first, each returning early or as an `if`, and the common path last. Then the checks read top to bottom in the order they apply, and the pattern is written once. A guard that holds for several patterns at once moves into each of them, or before the `match`. This holds in every match, an aggregate's commands as much as an `Option`. *Agreed with the user 2026-12-09.* The one exception is a key handler, which matches a key's name with what else is held as guards (`"Enter" if shift => …`, `"Enter" => …`): each key with its modifiers is a case of its own, and folding them would split one key's handling across the arm. *Agreed with the user 2026-12-20.*
- Use `thiserror` for every error type. Use `#[error(transparent)]` when wrapping another error whole.
- Every `expect` states the reason why it cannot fail: `.expect("a plain title is fine")`.
- **A function or constructor with more than four values takes structs instead**, each gathering values by what they are for, and named for that. `GuestsCore::new(stores, remembered, guards, clock)` takes `GuestStores` (what guests keeps of its own and the transactions it writes them in), `Remembered` (what it keeps from other features' messages) and `Guards` (what decides who may do what, and how often). Never one bag named for the call, as `GuestsCorePorts` or `…Params`: it moves the long list without saying anything about it. Four values or fewer stay plain parameters. A wiring's `Ports` is not such a bag: it is the ports of ports and adapters, the adapters a feature is built from, and it stays. *Decided 2026-12-18 with the user for the client, 2026-12-20 for the cores.*
- **What every feature needs is written once and borrowed, not copied.**
  - A core that keeps access implements `access::KeepsAccess`, one that keeps account names `accounts_support::KeepsAccountNames`, and one that keeps blocks `blocks_support::KeepsBlocks`: a few getters, and the hearing comes from the blanket impl.
  - An aggregate that may not be there is asked for with `latest_if_any` (or `latest_within_if_any`), and changed with `execute_if_any`, each answering `None` where nothing was ever recorded. No feature matches `ServiceError::NotFound` by hand to mean *none*.
  - A backend failure becomes the feature's error through its constructor, `.map_err(CatalogError::backend)`; no feature writes an `unreachable` of its own.
  - Who may do what is asked once, with `Authorizer::verdict(agent, act, project)`, and the feature turns `Allowed`, `ReadOnly` and `NotThere` into its own refusals.
  - A wiring keeps what the feature hears from the others in `wiring::Heard` (access and inbox, their migrations, the authorizer with or without accounts), and its tombstone chore is `ForgetOldTombstones::of`.
  - A feature's tests run on its real wiring, through a `tests/src/wiring.rs` with `a_workbench(..)`, not on a core built by hand or a fake authorizer. A test that must break one port on purpose may build its own.
  *Decided 2026-11-28 by the user, carried out 2026-12-19 for eleven features. Appearances, guests, members, scenes and statistics still build their cores by hand, and some tests still use `AllowingEverything`; they move over when they are next worked on.*
- Modules and re-exports that sit behind a cargo feature come last in their block: the `mod`s behind a feature after the other `mod`s, the `pub use`s after the other `pub use`s. They follow a blank line and are grouped by feature. This keeps what a build may leave out apart from what every build has. A feature's test module sits in that feature's group. The blank line also stops rustfmt from sorting them back in among the others.

## State messages

Most messages are events: each one says what happened, and a listener needs all of them, in order, to know where things stand. Sometimes another feature needs the whole of something instead, such as the outline of a book or the text of a scene. Then the owning feature does not make the listener replay its events with its own rules. It sends a **state message**: the whole state after a change.

- An event's routing key is **`<kind>.<event>`**, two parts and no more: the aggregate's kind and the event's name, the words within each joined by a hyphen, as `account.signed-up`, `guest.shut-out`, `reading-copy.made`. Every key so has the same shape, and a pattern selects by meaning: `account.*` is every event of an account, `*.deleted` everything deleted. `eventpublishing::routing_for` writes it from the kind and the event's name (`SIGNED_UP` becomes `signed-up`), and a follow-up a listener sends itself is named the same way, as `idea.sweep-more`. *Agreed with the user 2026-12-06; until then a name's words were split by dots too, as `account.signed.up`, which no pattern could tell apart from a deeper key.*
- The routing key is **`state.<what>.changed`**: `state.outline.changed`, `state.scene-text.changed`. Like `follow-up.`, the prefix lies outside every `<kind>.#`. So a listener to an aggregate's events never takes a state message for one of them, and the listener that sends it never hears its own message.
- The payload is a **`<What>StateDTO`**: `OutlineStateDTO`, `SceneTextStateDTO`. It carries the id, a `version` and the whole state. It never carries a change.
- A receiver **keeps only the newest version** and ignores one that is older or the same. A late message changes nothing, and a lost one is made good by the next.
- The sender may **send it again** at any time, for example after a change of format, for every aggregate it holds. So an old format only needs to stay readable as long as its messages may still be on their way.
- A state message is cheap to receive and dearer to send: every change sends all of it. Use one when the receiver needs the whole thing, not when it needs to react to what happened.

Two messages carry a whole state without this shape. `list-rebuild.changed` tells the whole state of one list's rebuild, and is ordered by its `changes` rather than a version. It comes from the library [rebuilds-support](libraries/rebuilds-support/README.md), not from a feature. `state.project.restated` tells a project again whole when the projects are asked to tell every project again. It is a restatement, not a change, so it ends in `restated` rather than `changed`.

## Writes that hold together

These points are checked in the review of every slice that writes data or sends messages. Each point is a fault that both integrity audits found more than once.

- **More than one port, one transaction.** A write may touch two stores. Examples are an event and its secret, or a row and its outbox entry. Such a write happens in one transaction. If that is not possible yet, a `// TODO` says why.
- **Check and act together.** Some checks decide whether a write happens: does it exist, is it still open, is this user allowed. Such a check is made inside the writing transaction, or under a lock that the other writer also takes. It is never made before the transaction.
- **Effects after the commit.** Some things happen after a write: a message is sent, an event is published, or the client navigates somewhere. These things happen only after the write has committed. Ask what is left if the process dies in between. Ask whether the next pass or a retry finishes the work.
- **Received twice, received late.** A message may arrive a second time. It may also arrive after a newer message, or while another instance handles its neighbour. The listener changes nothing the second time, and it keeps the newer version. In practice:
  - **Order by a version, never by the clock.** What a listener keeps carries the version of the message it came from, and a write passes only for a newer one. Two instances' clocks differ, so a time is no order. A DTO that may be heard out of order carries a `version`.
  - **Forgetting lays a tombstone, and remembering checks it.** Deleting a row is not enough, because a message heard late puts it back. Forgetting lays a tombstone in the same transaction, and every write that remembers checks it first. The feature's `forget-old-*-tombstones` chore forgets it after 31 days. Examples are `KnownAccounts::forget` and notifications' `Gone`.
  - **Erase from what you own.** What must be erased is found in the feature's own data or in the event store, and read in the erasing transaction. It is never picked from a list another listener fills, which may not have heard of the newest piece yet.
  - **Claim before an effect outside.** A mail, or any call that cannot be taken back, is claimed in a transaction before it is made. A second instance or a redelivery finds the claim and does nothing. What a crash between the claim and the call leaves is written beside it.
  - **Never drop with `Ok` what cannot be placed yet.** A message about something the listener has not heard of yet, such as a block for a project it does not know, returns an error so it is tried again. Only what a tombstone says is gone is dropped with `Ok`.

  *Sharpened 2026-12-23 with the user, after the ordering audit of 2026-12-22 found each of these broken somewhere.*
- **A listener writes in the inbox's transaction, or in none it holds.** A `KeptHandler` takes a message in within the transaction the inbox notes it in, and writes only there, so both commit together. A listener whose work runs in transactions of its own, as a sweep in batches or a mail does, is an `EffectHandler`, wired with `inboxed_effect`: the inbox asks first whether it heard the message, the work runs with no transaction open, and the message is noted after. Running that work twice must change nothing. A `KeptHandler` that ignores its transaction and writes in others holds SQLite's one write lock while waiting for it, and never finishes. *Found 2026-12-20 by the server journeys, in three listeners.*
- **Answers out of order.** In the client, asking again keeps only the newest answer (`Asking`). A press cannot start something twice (`Act`).

## Every instance works beside others

*Asked for by the user 2026-12-23.* **The service runs as several instances at once**, behind one address, on the same database and the same NATS. Any request, socket or message may reach any of them, and the next one may reach another. So everything is written as if a second instance stood beside it:

- **What decides something is kept where every instance reads it.** A ceremony under way, a sign-in already used, a lock or a count lives in the database, not in a map of one process. A map in memory is only a cache: losing it, or two instances holding different ones, may cost time but never change an answer.
- **What a socket is told is broadcast.** A client may follow from another instance than the one where the change happened. So tellers, access changes and live scenes go over `messaging::Broadcasting`, which reaches every instance, itself included.
- **A message is taken in by one instance, its neighbour perhaps by another at the same time.** So every listener follows "Received twice, received late" above.
- **A chore is done once.** It takes its lease before it does anything (`chores::LeasedChores`).
- **A secret that must agree is a setting.** Every instance is given the same `address_key` and passkey sealing key. A key drawn at start is good for its own instance alone.
- **It is tested with several instances.** A test that claims something holds across instances builds two of them in one process, on one store and one `InProcessBroadcasting`, as `relayed_scenes` and `key_service` do. What holds for the whole service is tested on three, each on a runtime of its own with pools and a NATS connection of its own, so one can crash or be swapped for a new one (`services/instance/tests/instances`). The browser suite runs through two behind one address (`npm run test:instances`).

## The app runs where a served instance cannot

*Settled with the user 2026-12-23, for the demo in the browser.* **The app is assembled in `services/assembly`, which builds for the browser too.** The two names say what each is: the assembly is every feature put together, and `services/instance` is one served instance of it. `Adapters` and `app` live there, and nothing in that crate needs a machine of its own. What only a served instance has lives in `services/instance`, the server around the app: reading the settings, the mail servers, NATS, serving the client's files, listening on a port.

- **The server connects, the app is handed what it connected to.** NATS comes in as a `Carrier` and mail as a `Mailer`, so the app never learns what carries its messages or sends its mails.
- **Code that cannot build for the browser is marked `#[cfg(served)]`.** The alias stands for `not(target_family = "wasm")`, and each crate that uses it sets it in a `build.rs` with `cfg_aliases`. Its dependencies go under `[target.'cfg(not(target_family = "wasm"))'.dependencies]`, since a manifest cannot use the alias. Cargo features are not used for this, because features add up across the whole build, so one crate forgetting `default-features = false` would bring the server back into the browser.
- **Such code is kept in modules of its own**, so a crate marks a `mod` and its `pub use`, not item after item.
- **The client's build for the page is the one cargo feature, `in-page`.** Both builds of the client run in the browser, so the target cannot tell them apart. Only `weaveling-demo` turns the feature on, so no served build can pick it up. The client keeps what it changes in modules of its own as well: `shared/networking/in_page.rs` hands each request to the app in the page, and `over_the_network.rs` holds what only the network build has. Without the feature, the client is built as it was before. An image fetched from the server is built with `shared::components::image`, never as a bare `html::img()`, since the page has no server to load an `<img src>` from; the editor's scripts fetch pictures through `js/pictures.js` for the same reason.
- **A socket is asked for with `sockets::Upgrade` and served as a `sockets::Socket`.** Served, they wrap axum's WebSocket. In the page, the client's transport puts the app's end of an in-memory pair on the request as `sockets::in_the_page::Arriving`, so the route, the recognising and the guards are the same either way.
- **Tasks and timers go through `runtime`.** Code the page runs spawns with `runtime::spawn`, waits with `runtime::sleep` and `runtime::interval`, does heavy work with `runtime::aside`, and keeps tasks together in `runtime::Tasks`, never through tokio's runtime itself, which a page does not have. A moment is `runtime::Instant`, which a paused test moves along, or `web_time::Instant` where the real time is meant. Tests may use tokio as they like.
- CI checks `weaveling-demo` for `wasm32-unknown-unknown`, a warning failing it.

## A list is kept by listening

*Decided with the user 2026-12-13.* **By default, a catalog is kept by a listener on the feature's own messages, apart from the transaction that changed the aggregate.** The listener takes only the aggregate's id from the message and reads the aggregate back from its store. So a message never needs to carry anything private, such as an address. The catalog keeps the newest version it heard, and a tombstone keeps a message heard late from bringing back what was forgotten.

The list may trail a change by a moment. Tests let it settle before they read it.

Keeping a catalog in the writing transaction instead needs a good reason, written beside it in a comment of its own. One such reason is a check that must read the list in the same transaction it writes in.

## A catalog crate's files

A feature's `adapters/catalog` crate that holds one port names its files for the backend alone: `memory.rs`, `postgres.rs`, `sqlite.rs` and `suite.rs`, with `postgres_tests.rs` and `sqlite_tests.rs`. One that holds several ports names each port's files `<port>_<backend>.rs`: `invitations_memory.rs`, `invitations_postgres.rs`, `invitations_sqlite.rs`, `invitations_suite.rs`. Then the bare `postgres.rs` and `sqlite.rs` keep only the feature's migrations and their ledger, and the rows that several ports read or write are turned into values in `kept/<table>.rs`. A reader so finds a port's three backends side by side, and never guesses which port a bare `memory.rs` belongs to. *Decided in the review of 2026-12-19, written down and carried out 2026-12-20.*

## Client

- What an author changes in an aggregate goes through the aggregate's **`WorkingCopy`**. For a list of aggregates, it goes through **`WorkingCopies`**. See `clients/web/src/shared/networking/working_copy/` and [ARCHITECTURE](./ARCHITECTURE.md#what-the-client-changes-and-what-it-is-told--decided). A change is:
  - shown at once,
  - sent one at a time with `If-Match`,
  - merged with an older change, where the newer change makes the older one unnecessary.

  More rules for working copies:
  - A button that starts a change shows `aria-busy` from `unanswered()` or `unanswered_on(&id)`.
  - Code that waits on a change awaits `intended(..)`. That resolves to `Ok` or to the refusal. The waiting code handles the refusal itself. `failed` only receives refusals of changes that nobody waits on.
  - A change may no longer fit what it was made for. Its intent's `still_fits` says so. Such a change is refused and is not tried again.
  - A list is read with `read_all`. One item is read again with `read_again(&id)`. An item is ended with `socket-ends`.
  - One aggregate is followed with `following` and `heard`. A view that notes changes made by others does that in `noticing_others`. It never does it for answers to its own changes.
  - Every aggregate uses a working copy. An `Act` remains only for things that create something or change nothing the client holds: signing in, signing up, a code, a reset. An `Asking` remains for reading again what no working copy holds.
- Some things are started once by a click or a key press and ask the server. Examples are saving, inviting, signing in, and writing in a section. Such a thing is an **`Act`** (`clients/web/src/shared/networking/act.rs`). An act is built once, with its body. It is started with `act.start(about)`. While it runs, starting it again does nothing. So a double click or a held key never runs it twice. Do not keep a flag of your own, and do not write `if busy { return }`. A run of small changes that are meant to add up is different. An example is a card moved by a held arrow key. Such changes are queued instead, not dropped.
- The button that starts an act shows that the act runs, with `.attr("aria-busy", move || act.busy())`. Where one act serves one button per row, it uses `busy_on(&about)`. `disabled` is kept for things that may not be done at all. `aria-busy` is what draws the sweeping line. The line appears only after 150 ms, so a quick answer never flickers.
- Some things an act does after its answer comes only make sense on the page the act was started from. Navigating elsewhere is the main example. Such things happen only if `here.still()` is true.
- Pages about an account, an instance or a project's members are built from the **blocks** in `clients/web/src/shared/components/blocks.rs`. The blocks are the page frame with its tabs, cards, list cards with their rows and marks, the usage bar, "Show more", and the card for something that cannot be undone. Their styles live in `scss/_blocks.scss`. A new page of this kind fills in these blocks. It does not draw its own frame or list. A row adapts to the width of its own list, not of the window, so the same row works on a phone, in a half-width card and in a dialog. Forms, fields, hints and selects take their styles from `scss/_forms.scss`, wherever they stand.
- **A dialog's actions sit below a line.** The row of buttons that ends a dialog (`.dialog-actions`) has a thin line above it that runs across the whole dialog, edge to edge, with space above and below it. This separates what the dialog asks from how it is answered. `.dialog .dialog-actions` in `scss/_overlays.scss` draws it for every dialog, so a dialog gets it by ending in a `.dialog-actions` row placed directly in the dialog, not inside another padded box. A dialog never draws its own line.
- Asking again for something that changes is an **`Asking`** (`clients/web/src/shared/networking/asking.rs`). Examples are a list, the open project, and one's roles. Call `asking.next()` before the request. Its answer is taken in only if `asking.is_latest(asked)` is true. So an answer that was read before a change, but arrives after it, never replaces what came later. The difference between the two: an `Act` stops a second press from starting. An `Asking` lets every request start and keeps only the newest answer.

- **A function or constructor with more than four values takes structs** instead, as in [Rust](#rust). `#[component]` is kept for what the router mounts as a page; a part anywhere else is a struct with `view()`, as above. *Decided 2026-12-18 with the user, for point 5 of the client rework; four values still read well, five rarely do.*
- **One file holds one thing you would give a name to**, with the private helpers only it uses. In the client that is one visible part: its struct, its `view()` and its small sub-views. Small value types may stay beside the type they belong to, and related DTOs may share a file. A module's `mod.rs` re-exports what it holds, so callers keep short paths. Tests longer than the code they test move into a `<file>_tests.rs` beside it, declared in the parent module under `#[cfg(test)]`, as the features' cores do (`account.rs` and `account_tests.rs`). The styles follow the same cut: one root for each feature, opened once in its own partial. *The rule noted 2026-11-28 by the user, after Java's one file for each class; tried and taken in 2026-12-18.*
- **The top of `clients/web/src` holds the features**, one folder each, beside `app` (the pages the router mounts), `shell`, `speech` and `instance`. Generic pieces, which know no feature, lie in `shared`: `shared/components` for the parts of the page, `shared/networking` for talking to the server and holding what it said, `shared/browser` for the browser, its address, its clock and what it keeps, and `ids` and `size` beside them. A part drawn by one feature only stays in that feature. A feature may use another feature's parts and ids where it shows that feature's things, as the reading view shows the feedback column and the writing view the prose editor; the part stays where its feature is. *Decided 2026-12-19 with the user, as point 10 of the client rework.*
- **The same thing is written the same way**, through one shared piece each:
  - a DTO becomes a client type in a free function `to_<thing>(dto)`, as on the server, never in a `From` impl;
  - a plain get is `http::got::<T>(url, subject)`;
  - words with values are `speech::say_with(key, &[("name", value.into())])`, or `speech::say_in(language, ..)` for a language given; no `FluentArgs` is built by hand;
  - a dialog footer of Cancel and a confirmation is `dialog::actions(cancel, confirm)`, with the catalog's one `cancel`;
  - an id is a type of its own, made by `crate::shared::ids::id! { Name }`;
  - a switch the browser keeps is a `kept::Switch::new(key, default)`.
  *Decided 2026-11-28 in the review, carried out 2026-12-19 as point 9 of the client rework.*

## HTTP

- A feature owns `/api/{its noun}`, in the plural: `/api/ideas`, `/api/boards`. Anything the service serves about itself, such as its health, lives under `/api/service/`. So no feature may be called `service`. A path says whose endpoint it is.

## Manifests

- Dependencies are grouped in this order: workspace crates, then this feature's own crates, then **foreign contracts**. The foreign contracts sit under a comment that says what they are. A feature may depend on another feature's `contract` crate, and on nothing else of that feature. It never depends on the other feature's `core`, and never on its adapters. The grouping makes a mistake obvious at a glance, for example an `ideas-core` in a `boards` manifest.

## SQL

- Statements are `const` items in SCREAMING_SNAKE case. Each one sits directly above the function that runs it. When a file grows past a couple of operations, give each operation its own file, with its constant next to it.
- Id columns are `TEXT COLLATE "C"`. Base62 ids only sort by age under byte order. A glibc locale would put `a` before `A`.
- **A value made of parts keeps each part in a column of its own**, named `<what>_kind` and `<what>_id`, as `subject_kind` and `subject_id` do, or `written_by_kind` and `written_by_id` for whoever wrote something. A column never holds `account:<id>` to be split again on reading. So a part is compared, indexed and keyed on its own. Where a kind has no id, as the system or a local instance, its id is empty rather than NULL, so the pair still keys a row and compares with `=`. *Decided with the user 2026-12-23; feedback's writers were split then. The event store's `agent` column still holds the whole agent.*
- **A stored moment is a count of microseconds since the Unix epoch**, `BIGINT` on PostgreSQL and `INTEGER` on SQLite, named `<what>_at` (or `_since`, `_until`). It is written with `clock::in_microseconds` and read with `clock::from_microseconds`, never as `TIMESTAMPTZ` or text. So both backends compare and sort moments as numbers, and an index serves both alike. `SystemClock` reads to the microsecond, so a moment kept in memory compares as the stored one does. Moments sent to others stay RFC 3339 text (`clock::text::serialize`). *Decided with the user 2026-12-22.*
- Each feature's schema is one migration, `0001`, and a change edits it in place. No instance keeps data yet that a second migration would have to carry over. Once one does, every change becomes a migration file of its own. *Decided with the user 2026-11, kept until there is persistent data.* `sqlx::migrate!` embeds the migrations **at compile time**. It cannot tell cargo that the `.sql` files are inputs. So to make a new migration take effect, touch a `.rs` file in the crate.
- **Changing what a catalog keeps raises its list's `*_SHAPE`**, such as `SCENE_CATALOG_SHAPE`, so the list is rebuilt once the version runs, as [rebuilds-support](libraries/rebuilds-support/README.md) describes. A list is rebuilt in place, one row after another, while the old rows are still read and written. So a schema change must work with rows of both kinds: a new column may be empty until its row is rebuilt, and a column no longer used is dropped in a later deploy.
