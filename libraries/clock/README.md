# clock

Time behind a port, so that nothing reaches for the system clock on its own.

`Clock::now()` is the only way anything in Weaveling learns what time it is. `SystemClock` answers with the real one; `FixedClock` answers with whatever a test set, and can be moved forward mid-test. That is what lets a test assert an exact `created_at`, watch `updated_at` move when something is renamed, or age an outbox entry past its retention window without waiting ninety days.

A test pins the moment and moves it on:

```rust
use std::sync::Arc;

use clock::{Clock, FixedClock};
use time::{Duration, OffsetDateTime};

let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
let for_the_ideas: Arc<dyn Clock> = clock.clone();

clock.set(OffsetDateTime::UNIX_EPOCH + Duration::hours(1));

assert_eq!(clock::text::serialize(clock.now()), "1970-01-01T01:00:00Z");
assert_eq!(clock::text::to_text(clock.now()), "1970-01-01T01:00:00.000000000Z");
```

A test writes a moment as **`clock::at(seconds)`**, which is that many seconds after the Unix epoch. Tests use this instead of their own helpers.

It matters most for event sourcing. An event's `occurred_at` is written once and replayed forever. So the moment has to come from somewhere a test can pin.

**A moment is stored as microseconds since the Unix epoch.** `clock::in_microseconds(at)` gives the number to store, and `clock::from_microseconds(stored)` reads it back, or none if no moment is that far away. `SystemClock` reads the present to the microsecond, with `clock::to_the_microsecond`, so what a feature keeps in memory compares as it does in a database. See [CONVENTIONS](../../CONVENTIONS.md#sql).

**`text::to_text(at)` writes an instant into a stored payload**, such as an event's JSON, as fixed-width UTC like `2026-10-07T11:22:33.123456789Z`. `text::read` parses it back. Columns never hold text moments; they hold microseconds, as above.

**`text::serialize(at)` is how an instant is sent to others.** Every contract (a REST response, a published event, a refusal) carries instants as RFC 3339 strings, such as `2026-10-07T11:22:33Z`. `text::read` parses those back too. It is a separate function from `to_text` on purpose. A payload keeps every digit, a contract needs the common form. Either may change without the other.
