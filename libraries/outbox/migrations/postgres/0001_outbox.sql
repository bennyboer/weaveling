CREATE TABLE outbox (
    entry           BIGSERIAL   PRIMARY KEY,
    aggregate       TEXT        NOT NULL,
    kind            TEXT        NOT NULL,
    version         BIGINT,
    message_id      UUID        NOT NULL,
    conversation    UUID        NOT NULL,
    caused_by       UUID,
    routing_key     TEXT        NOT NULL,
    payload         JSONB       NOT NULL,
    occurred_at     BIGINT      NOT NULL,
    written_at      BIGINT      NOT NULL DEFAULT (EXTRACT(EPOCH FROM NOW()) * 1000000)::BIGINT,
    claimed_until   BIGINT,
    claim           UUID,
    published_at    BIGINT
);

CREATE INDEX outbox_waiting ON outbox (entry) WHERE published_at IS NULL;
CREATE INDEX outbox_published ON outbox (published_at) WHERE published_at IS NOT NULL;
CREATE INDEX outbox_published_of ON outbox (aggregate, kind, routing_key) WHERE published_at IS NOT NULL;
