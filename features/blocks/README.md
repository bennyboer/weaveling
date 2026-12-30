# blocks

This feature keeps what someone does not want to hear from. An account, or an address without one, can keep a project from inviting it, and the instance from mailing it. Other features ask blocks before they invite or mail.

**A `Block` is an aggregate, one for each blocker, subject and purpose.** Whoever blocks (`BlockedBy`) is an account, or the digest of an address. What is blocked (`BlockedSubject`) is a project or the instance. What it is blocked from (`BlockedFrom`) is inviting or mailing. Inviting covers an invitation into a project and whatever the project shares. Mailing covers every mail someone did not ask for. A project is never blocked from mailing, and the instance is never blocked from inviting; asking for either is refused (`blocks-not-blockable`). A block is `Blocked`, may be `Lifted` and blocked again, and is `Forgotten` once its blocker or its subject is gone. Each block is claimed in the registry under its key, so asking twice finds the same block active (`Blocking::Found`). Its events are published as `block.blocked`, `block.lifted` and `block.forgotten`, with the block's id and version in the envelope.

**An account blocks through the REST routes.** `GET /api/blocks` lists its blocks, with each project's name where it is known. `POST /api/blocks` makes one (`BlockRequest`). `DELETE /api/blocks/{block}` lifts one. Only an account signed in can do this (`blocks-for-accounts`). A block someone else made is not there for anyone else.

**An address without an account blocks by a link mailed to it.** `POST /api/blocks/address/link` mails a link to the address, in the language asked. The link holds a token that stands for the address, so the address itself is never sent again. It lasts one day (`ADDRESS_LINK_LASTS`). Asking too often is held back (`blocks-tries-held-back`), and the hourly mail cap of the instance counts these mails too. `GET /api/blocks/address` lists the address's blocks through the token. `POST /api/blocks/unsubscribe` and `/resubscribe` block and allow mailing again from a link in a mail. Once an account signs up with the address, its blocks are the account's.

**Listeners keep what blocks needs to know.**

- `blocks-block-projects-for-addresses` blocks a project from inviting an address, when the guests feature tells that the address asked so.
- `blocks-remember-account-addresses` remembers each account's address, so the blocks of an address are found for its account.
- `blocks-forget-deleted-accounts` forgets the address of an account that was deleted, and lays a tombstone so nothing late brings it back. It asks for its blocks to be swept, as a follow-up in the outbox.
- `blocks-remember-projects` keeps the names of the projects, through [`projects-support`](../../libraries/projects-support/README.md). A deleted project leaves a tombstone, and its blocks are asked to be swept the same way.
- `forget-blocks-of-the-gone` takes these follow-ups and sweeps the blocks, a page at a time, each block forgotten in a transaction of its own. A block forgotten already counts as done, so it needs no inbox.

**Chores forget what is old.** `forget-ended-blocks` forgets whole the blocks lifted or forgotten long ago. `forget-old-blocks-tombstones`, `forget-old-blocks-tries` and `forget-old-blocks-hearings` forget old tombstones, old tries and old received messages.

**Its copy of the project names is rebuilt** (*rebuilds, 2026-12-30*). The chore `rebuild-block-lists` keeps the rebuild of `block-project-names`, the copy that `blocks-remember-projects` keeps. The copy may not read the projects' streams. So its rebuild asks the projects to tell every project again, and waits for them, as [projects-support](../../libraries/projects-support/README.md) and [rebuilds-support](../../libraries/rebuilds-support/README.md) describe. The listener `start-block-rebuilds` starts a rebuild when an operator asks for one. `finish-block-rebuilds` ends it once every project was told again.

**In memory, on PostgreSQL and on SQLite.** The events go through `adapters/store`'s codec. The list of blocks, the known accounts and the tombstones are in `adapters/catalog`, which runs one conformance suite on all three backends. Each part keeps its own migration ledger.
