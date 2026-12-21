CREATE TABLE refusals (
    refusal         TEXT    PRIMARY KEY,
    listener        TEXT    NOT NULL,
    message         TEXT    NOT NULL,
    occurred_at     TEXT    NOT NULL,
    attempts        INTEGER NOT NULL,
    why             TEXT    NOT NULL,
    given_up_at     TEXT    NOT NULL,
    acknowledged_at TEXT
);

CREATE INDEX refusals_by_listener ON refusals (listener, refusal);

CREATE INDEX refusals_by_occurred_at ON refusals (occurred_at, refusal);
