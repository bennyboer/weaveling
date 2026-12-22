CREATE TABLE deliveries (
    delivery        BIGSERIAL   PRIMARY KEY,
    listener        TEXT COLLATE "C" NOT NULL,
    message_id      UUID        NOT NULL,
    conversation    UUID        NOT NULL,
    caused_by       UUID,
    routing_key     TEXT        NOT NULL,
    payload         JSONB       NOT NULL,
    occurred_at     BIGINT      NOT NULL,
    attempts        INTEGER     NOT NULL DEFAULT 0,
    due_at          BIGINT      NOT NULL,
    claimed_until   BIGINT,
    claim           UUID,
    last_refusal    TEXT,
    UNIQUE (listener, message_id)
);

CREATE INDEX deliveries_due ON deliveries (listener, due_at, delivery);
