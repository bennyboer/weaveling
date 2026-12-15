CREATE TABLE notices (
    notice           TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    account          TEXT,
    project          TEXT,
    subject_kind     TEXT,
    subject_id       TEXT,
    about            TEXT    NOT NULL,
    channels         TEXT    NOT NULL,
    noted_at         TEXT    NOT NULL,
    dismissed_at     TEXT
);

CREATE INDEX notices_open_by_account ON notices (account, noted_at DESC, notice DESC)
    WHERE dismissed_at IS NULL;

CREATE INDEX notices_by_subject ON notices (subject_kind, subject_id)
    WHERE subject_id IS NOT NULL;


CREATE TABLE people (
    account          TEXT    PRIMARY KEY,
    name             TEXT    NOT NULL,
    email            TEXT    NOT NULL
);

CREATE UNIQUE INDEX people_by_email ON people (email);

CREATE TABLE account_languages (
    account          TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    language         TEXT    NOT NULL
);

CREATE TABLE project_names (
    project          TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    name             TEXT    NOT NULL
);

CREATE TABLE project_tombstones (
    project          TEXT    PRIMARY KEY,
    laid_at          TEXT    NOT NULL
);

CREATE INDEX project_tombstones_by_laid_at ON project_tombstones (laid_at);

CREATE TABLE notice_tombstones (
    notice           TEXT    PRIMARY KEY,
    laid_at          TEXT    NOT NULL
);

CREATE INDEX notice_tombstones_by_laid_at ON notice_tombstones (laid_at);

CREATE TABLE address_key (
    only_one         INTEGER PRIMARY KEY CHECK (only_one = 1),
    key              BLOB    NOT NULL
);

CREATE TABLE resubscribed_addresses (
    address          TEXT PRIMARY KEY,
    resubscribed_at  TEXT NOT NULL
);

CREATE INDEX resubscribed_addresses_by_time ON resubscribed_addresses (resubscribed_at);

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
