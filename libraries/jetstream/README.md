# jetstream

Weaveling's messages on a NATS server with JetStream, for the served version. Local mode keeps the in-process messaging of [messaging](../messaging/README.md). Without a NATS server set, the served version keeps it too, on PostgreSQL.

**One stream, named after its root.** `JetStream::connect(address, root)` connects to the server. The root is `weaveling` unless set otherwise, and only letters, digits, `-` and `_` can make one. `declare()` declares the stream, or brings the one there up to date, so an empty server needs nothing done by hand. The stream holds every subject beneath the root, and:

- **It keeps a message until every listener that hears it has taken it** (interest retention). A message nobody hears is not kept at all, so the consumers must be declared before anything is published.
- **A full stream refuses what is published** rather than dropping the oldest message, so the outbox tries it again.
- **No message is kept longer than `messaging::RETRIABLE_FOR`.** That stays below how long tombstones and the inbox are kept.
- **It remembers a message's id for `DEDUPLICATED_FOR`,** an hour, so a batch handed over again after a crash is stored once.

**A routing key is a subject beneath the root.** `idea.captured` is published on `weaveling.idea.captured`. A subscription becomes the subjects that hear the same: `*` stays as it is, and a `#` at the end hears no part or any number of them, so `idea.#` becomes `weaveling.idea` and `weaveling.idea.>`. A `#` before the last part cannot be said in NATS and is refused.

**`JetStreamPublisher` hands messages over.** Each message is stored whole as JSON, under its message id as `Nats-Msg-Id`. `publish_all` sends the whole batch without waiting, then waits for the stream to take each, in order, so a batch costs about one round trip. It stops at the first message refused.

**Tests run against a real NATS server**, the one `compose.yaml` starts, or `NATS_URL`. `test_harness::NatsFixture` gives each test a root and a stream of its own, and deletes it afterwards.

**Personal data:** what the messages carry, such as names and addresses in their payloads. A message goes once every listener that hears it has taken it.
