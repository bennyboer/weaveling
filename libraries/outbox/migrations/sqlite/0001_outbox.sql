CREATE TABLE outbox (
    entry           INTEGER PRIMARY KEY AUTOINCREMENT,
    aggregate       TEXT    NOT NULL,
    kind            TEXT    NOT NULL,
    version         INTEGER,
    message_id      TEXT    NOT NULL,
    conversation    TEXT    NOT NULL,
    caused_by       TEXT,
    routing_key     TEXT    NOT NULL,
    payload         TEXT    NOT NULL,
    occurred_at     INTEGER NOT NULL,
    written_at      INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER) * 1000000 + CAST(substr(strftime('%f', 'now'), 4) AS INTEGER) * 1000),
    claimed_until   INTEGER,
    claim           TEXT,
    published_at    INTEGER
);

CREATE INDEX outbox_waiting ON outbox (entry) WHERE published_at IS NULL;
CREATE INDEX outbox_published ON outbox (published_at) WHERE published_at IS NOT NULL;
CREATE INDEX outbox_published_of ON outbox (aggregate, kind, routing_key) WHERE published_at IS NOT NULL;
