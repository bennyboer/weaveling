# limits

How much the instance lets anyone do: how many of one thing may be kept in one place, and how often something may be done. This library holds how a limit is checked, counted and refused. Each feature holds its own limits as constants in its core, next to where it checks them, and the operator may set most of them in `[limits]`. The tables below list them all.

## How many may be kept

**A `Limit` names what it limits and how many may be kept.** `assert_room_for(adding, held)` refuses adding so many where so many are held already, if that would pass the limit. The refusal is a `LimitReached`, which names what is limited and how many may be kept. A feature wraps it in its own error, and its REST adapter answers it with `Problem::limit_reached`: `409 limit-reached`, with `most` saying how many may be kept. The client words every such refusal alike (`refused-limit-reached`). `at_most` makes the same limit with another number, as the operator set it.

| Limit | Most | Checked by |
|---|---|---|
| `projects_core::PROJECTS_PER_ACCOUNT` | 200 | projects, starting one: those the account is a member of, and those in the trash it owns; the operator sets it otherwise with `limits.projects_each_account` |
| `scenes_core::SCENES_PER_PROJECT` | 10,000 | scenes, creating one, counted in the transaction it is created in; the operator sets it otherwise with `limits.scenes_each_project` |
| `ideas_core::IDEAS_PER_PROJECT` | 10,000 | ideas, capturing one |
| `outline_core::SECTIONS_PER_OUTLINE` | 5,000 | the outline aggregate, adding a section |
| `outline_core::SECTION_DEPTH` | 10 | the outline aggregate, adding, moving or demoting a section; a section at the top lies one deep |
| `scenes_core::IDEA_LINKS_PER_SCENE` | 500 | scenes, linking an idea not linked yet |
| `readings_core::READING_COPIES_PER_PROJECT` | 100 | readings, making a copy; the operator sets it otherwise with `limits.reading_copies_each_project` |
| `comments_core::COMMENTS_PER_READING_COPY` | 10,000 | feedback, drafting on a copy |
| `comments_core::COMMENTS_ON_THE_LIVE_WORK` | 100,000 | comments, keeping one on the live work |
| `comments_core::REPLIES_PER_COMMENT` | 500 | feedback, replying |
| `comments_core::DRAFTS_PER_READING_COPY` | 1,000 | feedback, drafting, for each giver |
| `invitations_core::MEMBERS_PER_PROJECT` | 100 | invitations, inviting into a project |
| `invitations_core::OPEN_INVITATIONS_PER_PROJECT` | 200 | invitations, inviting into a project: the people with an invitation open, each counted once |
| `guests_core::OPEN_INVITATIONS_PER_SUBJECT` | 200 | guests, inviting onto a project or a reading copy |
| `guests_core::GUESTS_PER_PROJECT` | 1,000 | guests, joining: a guest beyond it still joins, but the project does not know them to invite again |
| `guests_core::JOINING_BY_ONE_LINK` | 1,000 | guests, the `at_most` of a link made for anyone |
| `accounts_core::SESSIONS_PER_ACCOUNT` | 50 | accounts, beginning a session ends the oldest beyond it |
| `accounts_core::SESSIONS_OWING_PER_ACCOUNT` | 10 | accounts, the same for sessions that still owe a second factor, counted apart |

**Most counts lag a little.** Many features count from a list kept a moment after each change, so two requests at once, or one right after another, may pass a limit by one or two. The limits are there so that no account fills the instance, not to be exact. Scenes count in the transaction a scene is created in, and the outline and the sessions are exact.

## How often

There are two kinds of limit on how often something may be done. A `RateLimit` allows so many tries in each stretch of time. A `TriesLimit` lets so many tries in free, and then each further try waits a little longer. Both are counted in `Throttles`, by **what is guarded** and by **whom it is about**.

**A rate limit.** A `RateLimit` names how many tries in each stretch of what length, such as `RateLimit::hourly(5)`. Each stretch is counted afresh (`stretch_of`). A stretch is a day at most, as counts are forgotten after a day. A `RateLimiter` counts tries against one, in the throttles it was made with: `admit` across the whole instance, `admit_about` for one account, address or IP address. `admission_about` asks without counting and `count_about` counts once a try succeeded, so that a try refused for another reason uses up nothing. Several features share one limiter by holding clones of it. `apart` makes another limiter in the same throttles, counted on its own under another name. `allowing` gives a limiter another rate limit, as the operator set it. Past a rate limit, the feature refuses with `429` and `Retry-After`, the wait until the next stretch.

**A shared rate limit.** A `SharedRateLimit` is a rate limit shared out between named shares in percent, rounded down. What no share gets is left to everything else. `limit_of(name)` and `left_to_the_rest()` hand each part out as a `RateLimit`. The instance's mail is one: the codes, the notices and the guests' own links each get a share, and each share is its own `RateLimiter`, so spam that causes notices keeps nobody from the code they sign in with.

**A tries limit.** A `TriesLimit` says how many tries are free. After those, each try must wait:

- one minute after the first try over the limit,
- then two minutes, four, eight, and so on, doubling each time,
- up to one hour, and no further.

The wait never grows beyond an hour, unless a guard says otherwise (`waiting_at_most`). An endless wait would lock out the owner of an address. And anyone who types that address could cause it. The wait is counted from the last try, and it shrinks as time passes. Tries that are a day old are forgotten. `Tries::wait_before_next(limit, now)` returns how long to wait, or nothing.

The invitations feature lets one address be invited three times free. After that, the next try must wait:

```rust
use limits::{Admission, Throttles, TriesLimit};

const INVITING: &str = "inviting";
pub const INVITING_AN_ADDRESS: TriesLimit = TriesLimit::free(3);

match self
    .throttles
    .admit(INVITING, to.as_str(), self.inviting_an_address, self.clock.now())
    .await?
{
    Admission::Admitted => {}
    Admission::Wait(wait) => return Err(InvitationsError::Throttled { wait }),
}
```

**Admitted and counted in one step.** `admit(guarded, about, limit, at)` decides based on the limit. It counts the try only when it lets the try through. Both happen as one step. This has two effects:

- Tries sent together cannot all read a count below the limit before any of them is counted.
- A try that is refused because it must wait is not counted. So impatience alone never makes the wait longer. Neither does someone who keeps typing another person's address.

`Tries::admitted` holds the decision. It returns what an admitted try leaves behind, or how long a refused try must wait. So every backend decides the same way:

- Memory decides under its lock.
- PostgreSQL and SQLite read, and then write only if nothing changed since. The write is either an insert that does nothing if another try got there first, or an update that only matches the count and moment that were read. If another try was counted in between, they read again.

`tries` reads the count. `clear` resets it, for example after a correct password.

**The count sits behind a port.** `Throttles` counts tries by what is guarded and by whom it is about. For example, signing in, and an address. So one person's mistakes never slow down another person. And one kind of try never slows down another kind. Tries sent at the same moment are admitted no more often than the limit allows. The conformance suite proves this by sending twenty at once. There are implementations in memory, on PostgreSQL and on SQLite. Each feature creates the table in its own database, under a ledger of its own.

**Old tries are also deleted for good.** `Throttles::forget_tried_before(before, at_most)` deletes the counts whose last try was before `before`, oldest first. The chore `ForgetOldTries` does this every hour, for counts that are a day old (`Tries::FORGOTTEN_AFTER`). Such counts no longer count for anything, and they name an address, an account or an IP address. Each feature that counts tries names this chore and wires it over its throttles: `forget-old-account-tries`, `forget-old-invitation-tries`, `forget-old-guests-tries`, `forget-old-blocks-tries`, `forget-old-project-tries`, `forget-old-readings-tries`, `forget-old-asset-tries` and `forget-old-comments-tries`.

| Rate limit | Unless set | Counted for | Set as |
|---|---|---|---|
| `projects_core::STARTING_PROJECTS_ALLOWED` | 5 an hour | an account starting projects | `limits.starting_projects` |
| `readings_core::MAKING_READING_COPIES_ALLOWED` | 30 an hour | an account making reading copies | `limits.making_reading_copies` |
| `assets_core::UPLOADING_ALLOWED` | 100 an hour | an account uploading or copying assets | `limits.uploading` |
| `comments_core::COMMENTING_ALLOWED` | 300 an hour | an account or a guest beginning drafts and replies | `limits.commenting` |
| `invitations_core::INVITING_ALLOWED`, `guests_core::INVITING_GUESTS_ALLOWED` | 20 an hour | an account inviting into projects, and to reading copies, counted apart | `limits.inviting` |
| `EACH_IP_ADDRESS_ALLOWED` in assembly | 1000 an hour | an IP address asking while nobody is recognised | `limits.each_ip_address` |
| the mail, a `SharedRateLimit` | 200 an hour: codes, notices and guests' own links 30% each, the rest 20 | the whole instance | `mail.most`, `mail.per`, `mail.shares` |
| `notifications_core::NOTICES_TO_AN_ADDRESS_ALLOWED` | 10 an hour | notices mailed to one address | |

| Tries limit | Free | Counted for | Set as |
|---|---|---|---|
| `AccountTries::signing_in` | 5 | an address signing in | `limits.tries.signing_in` |
| `AccountTries::sending_codes` | 3 | an address sent codes | `limits.tries.sending_codes` |
| `AccountTries::checking_second_factor` | 5 | an account giving its second factor | `limits.tries.checking_second_factor` |
| `AccountTries::confirming_password` | 5 | an account confirming its password | `limits.tries.confirming_password` |
| `AccountTries::guessing_codes` | 10, its wait growing up to a day | an address guessing a code | `limits.tries.guessing_codes` |
| `blocks_core::ADDRESS_LINKS_ASKED` | 3 | an address asking for the link to what it blocks | `limits.tries.asking_for_address_links` |
| `invitations_core::INVITING_AN_ADDRESS`, `GuestTries::inviting_an_address` | 3 | an address invited, into a project or as a guest | `limits.tries.inviting_an_address` |
| `GuestTries::passwords` | 5 | wrong passwords for one link | `limits.tries.guest_passwords` |
| `GuestTries::mailing_joined_links` | 3 | an address mailed its own link on joining | `limits.tries.mailing_joined_links` |
| `GuestTries::mailing_own_links_again` | 3 | an address sent its own link again | `limits.tries.mailing_own_links_again` |

The operator sets only how many tries are free. How long the waits grow stays each guard's own.

## By IP address

**Mostly by address or account, and by IP address only generously.** Many people share one IP address behind a NAT, so a limit by IP address would let one person slow down all of them. So the guards above count by address or account. Only what anyone may ask without being recognised, such as signing up, signing in, codes and guests' links, is also counted by IP address, in assembly, with one generous rate limit (`limits.each_ip_address`, 1000 an hour unless set). Only what may change something is counted, never reading. The IP address is the last one the proxy in front forwarded (`X-Forwarded-For`), or else whoever connected. Caddy sets the forwarded address itself, so a caller cannot choose it. An instance served without a proxy should know that a caller could name any address there. Past the limit, the request is refused as `too-many-tries` (429), worded as the accounts word it. The counts are kept in the throttles of accounts, and forgotten with theirs.

**Why one library.** Each feature keeps its own counts, in its own database, and decides what is free and how often. But how a limit is counted and refused must be one and the same: how long a wait grows, when tries are forgotten, and how a stretch is counted.
