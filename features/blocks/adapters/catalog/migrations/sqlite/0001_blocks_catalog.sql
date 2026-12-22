CREATE TABLE blocks (
    block           TEXT PRIMARY KEY,
    blocker_kind    TEXT NOT NULL,
    blocker         TEXT NOT NULL,
    subject_kind    TEXT NOT NULL,
    subject         TEXT NOT NULL,
    blocked_from    TEXT NOT NULL
);

CREATE INDEX blocks_by_blocker ON blocks (blocker_kind, blocker, block);

CREATE INDEX blocks_by_subject ON blocks (subject_kind, subject, block);

CREATE TABLE known_projects (
    project     TEXT PRIMARY KEY,
    name        TEXT    NOT NULL,
    version     INTEGER NOT NULL
);

CREATE TABLE known_project_tombstones (
    project     TEXT PRIMARY KEY,
    laid_at     TEXT NOT NULL
);

CREATE INDEX known_project_tombstones_by_laid_at ON known_project_tombstones (laid_at, project);

CREATE TABLE lifted_blocks (
    block       TEXT PRIMARY KEY,
    lifted_at   TEXT NOT NULL
);

CREATE INDEX lifted_blocks_by_lifted_at ON lifted_blocks (lifted_at, block);

CREATE TABLE known_accounts (
    account     TEXT PRIMARY KEY,
    address     TEXT NOT NULL
);

CREATE INDEX known_accounts_by_address ON known_accounts (address, account);

CREATE TABLE known_account_tombstones (
    account     TEXT PRIMARY KEY,
    laid_at     TEXT NOT NULL
);

CREATE INDEX known_account_tombstones_by_laid_at ON known_account_tombstones (laid_at, account);
