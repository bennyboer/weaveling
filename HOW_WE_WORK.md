# How we work

How work on Weaveling is cut, built and handed over for review. [CONVENTIONS](./CONVENTIONS.md) says how the code looks; [ROADMAP](./ROADMAP.md) says what comes next.

## Small reviews

Every change is handed over as a reviewable portion that is comfortable to read in one sitting.

- **Aim for under 500 changed lines and under 5 changed files.** These are two limits, and crossing either one is a reason to cut again. Lines count as added plus removed.
- **Only code that does something counts.** Tests, translations, documentation, styles, manifests such as `Cargo.toml`, re-exports and `mod` lines do not count. Migrations do count, because they change the schema.
- **The limits are soft.** A portion slightly over them, or one whose change is simple, may stay as it is. When in doubt, ask the developer before starting.
- **Cut before building.** Count the files a plan names before starting. If it names too many, propose a finer cut first.
- **Work already done can still be cut.** If a finished portion turned out too large, suggest how to split it into several reviews before it is handed over.
- **Unfinished work is marked.** Where a portion leaves something for later, it lands as a stub with a `// TODO <slice>` comment naming the slice that finishes it. This is the one exception to the rule against comments.

## One feature at a time

A portion changes one feature only. The client's part of a feature and the feature's backend count as one: `clients/web/src/guests` and `features/guests` together are the guests feature.

Shared code, such as a library under `libraries` or the client's shared modules, counts as another feature. A portion may touch more than one feature only for a sweep that follows a change to shared code, or when the developer agrees.

## Top down

A feature is built from the client downwards:

1. The client first, against REST routes and service methods that are stubs marked `// TODO`.
2. Then one layer further down in each portion: the service, the domain, the ports, the adapters and the databases.

The client shows what the layers below it must answer, so each layer is built knowing what it is for.

## Handing a portion over

Each portion ends with a short summary for the reviewer:

- **What changed**, in a few sentences.
- **A review order**: the files to read first, each with a sentence on why it comes in that place. For example: "the contract first, because everything else speaks it; then the route; then the client that calls it."
- **What was run**: which tests, and whether they passed.

## Reviews, on a rhythm

*Agreed 2026-11-05, after two integrity audits that each found real faults.*

- **Each portion** that writes or tells something is checked against [writes that hold together](./CONVENTIONS.md#writes-that-hold-together) as part of its review. This takes minutes, not an audit. A portion that only draws skips it.
- **Each milestone**, before it counts as done, goes through this checklist:
  1. The CI steps are green, and so are the browser suites the milestone touched.
  2. Several reviewer agents read the whole workspace at once, one per topic. Each is read-only, gets the milestone's part of the [ROADMAP](./ROADMAP.md), and reads the code, not the slices' summaries:
     - **integrity**: races, crash windows, write skew, and messages received twice, late or two at once, against [writes that hold together](./CONVENTIONS.md#writes-that-hold-together);
     - **security**: who may do what, asked inside the writing transaction; what a guest or a signed-out visitor can reach; throttles; personal data in logs, messages and mails;
     - **feature completeness**: every item of the milestone works end to end, in all five languages, with its tests; what is left over is in the TODO;
     - **conventions**: [CONVENTIONS](./CONVENTIONS.md), names included;
     - **simplify**: what grew more complex than it needs to be, and what is done the same way in several places and wants one shared helper or library.
  3. Their findings are merged into one audit in the [TODO](./TODO.md), without duplicates. The order of fixing is agreed with the user, and the fixes come in slices.

  *The checklist replaced the two reads, an integrity audit and a simplify review, on 2026-12-23, decided with the user instead of a standing auditor agent.*
- **When the concurrency model changes**, an integrity audit of its own comes before building.
