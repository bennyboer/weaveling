CREATE TABLE kept_blocks (
    block            TEXT COLLATE "C" PRIMARY KEY,
    blocker_kind     TEXT COLLATE "C",
    blocker          TEXT COLLATE "C",
    subject_kind     TEXT COLLATE "C",
    subject          TEXT COLLATE "C",
    blocked_from     TEXT COLLATE "C",
    active           BOOLEAN          NOT NULL,
    version          BIGINT           NOT NULL
);

CREATE INDEX kept_blocks_by_what_they_block
    ON kept_blocks (blocker_kind, blocker, subject_kind, subject, blocked_from);

CREATE TABLE kept_block_tombstones (
    block            TEXT COLLATE "C" PRIMARY KEY,
    laid_at          TIMESTAMPTZ      NOT NULL
);

CREATE INDEX kept_block_tombstones_by_laid_at ON kept_block_tombstones (laid_at);
