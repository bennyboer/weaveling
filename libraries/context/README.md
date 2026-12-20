# context

The keys under which an event names what it is about, beyond its own aggregate.

A core sets them on its `AggregateContext`, so that whoever hears the event can tell which project it
belongs to, or which subject and account a guest is about. They live here, apart from any contract,
because a core must not depend on a contract crate. The contracts re-export the keys their messages
carry, so listeners keep reading them where they did.

```rust
use eventsourcing::AggregateContext;

let told = AggregateContext::default().with(context::PROJECT, "project_1");
```
