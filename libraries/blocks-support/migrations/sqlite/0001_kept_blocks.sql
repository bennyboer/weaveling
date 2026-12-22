CREATE TABLE kept_blocks (
    block            TEXT    PRIMARY KEY,
    blocker_kind     TEXT,
    blocker          TEXT,
    subject_kind     TEXT,
    subject          TEXT,
    blocked_from     TEXT,
    active           INTEGER NOT NULL,
    version          INTEGER NOT NULL
);

CREATE INDEX kept_blocks_by_what_they_block
    ON kept_blocks (blocker_kind, blocker, subject_kind, subject, blocked_from);
