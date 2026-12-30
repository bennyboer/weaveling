CREATE TABLE refusals (
    refusal         TEXT    PRIMARY KEY,
    listener        TEXT    NOT NULL,
    message         TEXT    NOT NULL,
    occurred_at     INTEGER NOT NULL,
    attempts        INTEGER NOT NULL,
    why             TEXT    NOT NULL,
    given_up_at     INTEGER NOT NULL,
    acknowledged_at INTEGER
);

CREATE INDEX refusals_by_listener ON refusals (listener, refusal);

CREATE INDEX refusals_by_occurred_at ON refusals (occurred_at, refusal);

CREATE TABLE refusals_rebuilt (
    listener     TEXT    PRIMARY KEY,
    rebuilt_from INTEGER NOT NULL
);
