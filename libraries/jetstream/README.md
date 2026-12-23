# jetstream

Weaveling's messages on a NATS server with JetStream, for the served version. Local mode keeps the in-process messaging of [messaging](../messaging/README.md). Without a NATS server set, the served version keeps it too, on PostgreSQL.

**One stream, named after its root.** `JetStream::connect(address, root)` connects to the server. The root is `weaveling` unless set otherwise, and only letters, digits, `-` and `_` can make one. `declare()` declares the stream, or brings the one there up to date, so an empty server needs nothing done by hand. The stream holds every subject beneath the root, and:

- **It keeps a message until every listener that hears it has taken it** (interest retention). A message nobody hears is not kept at all, so the consumers must be declared before anything is published.
- **A full stream refuses what is published** rather than dropping the oldest message, so the outbox tries it again.
- **`FillingAlarm` is the chore that watches how full the stream is.** Once the stream is filled past 80% of its limit, it logs an error that names the listeners holding the most messages. It logs it again every hour while the stream stays that full, and once more when there is room again. Whoever raises the alarm takes the chore lease `stream-alarm` for an hour, and whoever calms it hands the lease back. So with several instances, each is logged once.
- **No message is kept longer than `messaging::RETRIABLE_FOR`.** That stays below how long tombstones and the inbox are kept.
- **It remembers a message's id for `DEDUPLICATED_FOR`,** an hour, so a batch handed over again after a crash is stored once.

**A routing key is a subject beneath the root.** `idea.captured` is published on `weaveling.idea.captured`. A subscription becomes the subjects that hear the same: `*` stays as it is, and a `#` at the end hears no part or any number of them, so `idea.#` becomes `weaveling.idea` and `weaveling.idea.>`. A `#` before the last part cannot be said in NATS and is refused.

**`JetStreamPublisher` hands messages over.** Each message is stored whole as JSON, under its message id as `Nats-Msg-Id`. `publish_all` sends the whole batch without waiting, then waits for the stream to take each, in order, so a batch costs about one round trip. It stops at the first message refused.

**`JetStreamConsumer` takes each kept listener's messages from a durable consumer of its own**, named after the listener. `declare()` declares them, or brings their filters up to date: the subjects the listener's subscriptions hear, those another one covers dropped, and `redeliver.<listener>`. JetStream never gives up on a message by itself. The listener's own count does:

- **Handled, a message is acked**, and the ack waits for the server's answer.
- **Refused, it is offered again** after `messaging::again_after`, 0.2 seconds at first and longer each time.
- **Refused on the last attempt, `refusal.given-up` is published first** and the message acked only then. If that cannot be published, the message is offered again. A message telling of giving up is never given up on.
- **A long handling keeps its message.** Every third of `ACK_WAIT` the consumer tells JetStream the message is still in hand, so it is not offered to another. It stops telling so after `IN_HAND_AT_MOST`, five minutes, so a handler that hangs does not keep its message forever: JetStream offers it again once `ACK_WAIT` ran out.
- **A redelivery goes only to the listener it names**, which is handed the message it refused. Another listener hearing it, such as one hearing `#`, passes over it.
- **A listener held up holds up no other**, as each pulls from its own consumer. A message waits without holding the feature's connections or a place among those handled at once.
- **Stopped, it pulls nothing more** and settles what it holds before it returns.

**`FleetingSubscriptions` hands fleeting listeners what they hear over plain NATS**, the live broadcasts among them. Every instance subscribes for itself, so each hears every message, and its own connected clients are told. Nothing is kept for them: what comes while an instance does not listen is lost to it, and a message refused or unreadable is let go by. `subscribe` returns once the server knows of every subscription, so what is published from then on reaches them. Stopped, they take nothing more and let the message in hand be handled.

**`NatsBroadcasting` broadcasts what is told over plain NATS** on `broadcast.<root>.<topic>`, for [broadcasting](../messaging/README.md) live tellings to every instance. The subject lies outside the stream, so nothing broadcast is kept, and no listener hears it. What is broadcast is sent in order. While the server is out of reach, up to 1,024 wait to be sent, and what comes beyond is lost.

**Tests run against a real NATS server**, the one `compose.yaml` starts, or `NATS_URL`. `test_harness::NatsFixture` gives each test a root and a stream of its own, and deletes it afterwards.

**Personal data:** what the messages carry, such as names and addresses in their payloads. A message goes once every listener that hears it has taken it.
