CREATE TABLE claims (
    kind        TEXT NOT NULL,
    key         TEXT NOT NULL,
    id          TEXT NOT NULL,
    claimed_at  INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER) * 1000000 + CAST(substr(strftime('%f', 'now'), 4) AS INTEGER) * 1000),
    PRIMARY KEY (kind, key)
);
