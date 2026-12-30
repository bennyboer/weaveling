CREATE TABLE events (
    aggregate       TEXT        COLLATE "C" NOT NULL,
    kind            TEXT        NOT NULL,
    version         BIGINT      NOT NULL,
    name            TEXT        NOT NULL,
    body            JSONB       NOT NULL,
    body_version    BIGINT      NOT NULL,
    agent           TEXT        NOT NULL,
    occurred_at     BIGINT      NOT NULL,
    is_snapshot     BOOLEAN     NOT NULL,
    context         JSONB       NOT NULL DEFAULT '{}',
    written_at      BIGINT      NOT NULL DEFAULT (EXTRACT(EPOCH FROM NOW()) * 1000000)::BIGINT,

    PRIMARY KEY (aggregate, kind, version)
);

CREATE INDEX events_snapshots ON events (aggregate, kind, version DESC) WHERE is_snapshot;

CREATE INDEX events_streams ON events (kind, aggregate);

CREATE TABLE ended_streams (
    aggregate   TEXT    NOT NULL,
    kind        TEXT    NOT NULL,
    ended_at    BIGINT  NOT NULL,

    PRIMARY KEY (aggregate, kind)
);

CREATE INDEX ended_streams_by_time ON ended_streams (kind, ended_at, aggregate);
