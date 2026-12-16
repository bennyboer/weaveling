CREATE TABLE invitation_summaries (
    invitation       TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    email            TEXT    NOT NULL,
    issued_by        TEXT,
    issued_at        TEXT    NOT NULL,
    until            TEXT    NOT NULL,
    outcome          TEXT    NOT NULL,
    declined_for     TEXT,
    project          TEXT,
    project_role     TEXT,
    retire_after     TEXT    NOT NULL,
    digest           TEXT    NOT NULL,
    -- The account it was made for, where the inviter picked it by its name; its address is then never told.
    for_account      TEXT
);

CREATE INDEX invitation_summaries_by_project ON invitation_summaries (project, invitation);

CREATE INDEX invitation_summaries_by_email ON invitation_summaries (email, invitation);

CREATE UNIQUE INDEX invitation_summaries_by_digest ON invitation_summaries (digest);

CREATE TABLE people (
    account          TEXT    PRIMARY KEY,
    name             TEXT    NOT NULL,
    email            TEXT    NOT NULL
);

CREATE TABLE project_names (
    project          TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    name             TEXT    NOT NULL
);

CREATE TABLE project_trash (
    project          TEXT PRIMARY KEY,
    version          INTEGER NOT NULL,
    in_the_trash     BOOLEAN NOT NULL
);

CREATE TABLE project_tombstones (
    project          TEXT    PRIMARY KEY,
    laid_at          TEXT    NOT NULL
);

CREATE INDEX project_tombstones_by_laid_at ON project_tombstones (laid_at);

CREATE TABLE invitation_tombstones (
    invitation       TEXT PRIMARY KEY,
    laid_at          TEXT NOT NULL
);

CREATE INDEX invitation_tombstones_by_laid_at ON invitation_tombstones (laid_at);

CREATE TABLE token_key (
    only_one         INTEGER PRIMARY KEY CHECK (only_one = 1),
    key              BLOB    NOT NULL
);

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

CREATE TABLE kept_block_tombstones (
    block            TEXT    PRIMARY KEY,
    laid_at          TEXT    NOT NULL
);

CREATE INDEX kept_block_tombstones_by_laid_at ON kept_block_tombstones (laid_at);
