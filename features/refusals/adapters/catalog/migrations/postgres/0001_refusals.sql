CREATE TABLE refusals (
    refusal         TEXT COLLATE "C" PRIMARY KEY,
    listener        TEXT COLLATE "C" NOT NULL,
    message         JSONB            NOT NULL,
    occurred_at     TIMESTAMPTZ      NOT NULL,
    attempts        INTEGER          NOT NULL,
    why             TEXT             NOT NULL,
    given_up_at     TIMESTAMPTZ      NOT NULL,
    acknowledged_at TIMESTAMPTZ
);

CREATE INDEX refusals_by_listener ON refusals (listener, refusal);

CREATE INDEX refusals_by_occurred_at ON refusals (occurred_at, refusal);
