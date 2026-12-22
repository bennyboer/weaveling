CREATE TABLE deliveries (
    delivery        INTEGER PRIMARY KEY AUTOINCREMENT,
    listener        TEXT    NOT NULL,
    message_id      TEXT    NOT NULL,
    conversation    TEXT    NOT NULL,
    caused_by       TEXT,
    routing_key     TEXT    NOT NULL,
    payload         TEXT    NOT NULL,
    occurred_at     INTEGER NOT NULL,
    attempts        INTEGER NOT NULL DEFAULT 0,
    due_at          INTEGER NOT NULL,
    claimed_until   INTEGER,
    claim           TEXT,
    last_refusal    TEXT,
    UNIQUE (listener, message_id)
);

CREATE INDEX deliveries_due ON deliveries (listener, due_at, delivery);
