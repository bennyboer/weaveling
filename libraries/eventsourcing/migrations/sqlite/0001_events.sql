CREATE TABLE events (
    aggregate       TEXT    NOT NULL,
    kind            TEXT    NOT NULL,
    version         INTEGER NOT NULL,
    name            TEXT    NOT NULL,
    body            TEXT    NOT NULL,
    body_version    INTEGER NOT NULL,
    agent           TEXT    NOT NULL,
    occurred_at     INTEGER NOT NULL,
    is_snapshot     INTEGER NOT NULL,
    context         TEXT    NOT NULL DEFAULT '{}',
    written_at      INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER) * 1000000 + CAST(substr(strftime('%f', 'now'), 4) AS INTEGER) * 1000),

    PRIMARY KEY (aggregate, kind, version)
);

CREATE INDEX events_snapshots ON events (aggregate, kind, version DESC) WHERE is_snapshot;

CREATE INDEX events_streams ON events (kind, aggregate);

CREATE TABLE ended_streams (
    aggregate   TEXT    NOT NULL,
    kind        TEXT    NOT NULL,
    ended_at    INTEGER NOT NULL,

    PRIMARY KEY (aggregate, kind)
);

CREATE INDEX ended_streams_by_time ON ended_streams (kind, ended_at, aggregate);
