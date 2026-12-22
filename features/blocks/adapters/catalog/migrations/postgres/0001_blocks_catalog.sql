CREATE TABLE blocks (
    block           TEXT COLLATE "C" PRIMARY KEY,
    blocker_kind    TEXT COLLATE "C" NOT NULL,
    blocker         TEXT COLLATE "C" NOT NULL,
    subject_kind    TEXT COLLATE "C" NOT NULL,
    subject         TEXT COLLATE "C" NOT NULL,
    blocked_from    TEXT COLLATE "C" NOT NULL
);

CREATE INDEX blocks_by_blocker ON blocks (blocker_kind, blocker, block);

CREATE INDEX blocks_by_subject ON blocks (subject_kind, subject, block);

CREATE TABLE known_projects (
    project     TEXT COLLATE "C" PRIMARY KEY,
    name        TEXT             NOT NULL,
    version     BIGINT           NOT NULL
);

CREATE TABLE known_project_tombstones (
    project     TEXT COLLATE "C" PRIMARY KEY,
    laid_at     TIMESTAMPTZ      NOT NULL
);

CREATE INDEX known_project_tombstones_by_laid_at ON known_project_tombstones (laid_at, project);

CREATE TABLE lifted_blocks (
    block       TEXT COLLATE "C" PRIMARY KEY,
    lifted_at   TIMESTAMPTZ      NOT NULL
);

CREATE INDEX lifted_blocks_by_lifted_at ON lifted_blocks (lifted_at, block);

CREATE TABLE known_accounts (
    account     TEXT COLLATE "C" PRIMARY KEY,
    address     TEXT COLLATE "C" NOT NULL
);

CREATE INDEX known_accounts_by_address ON known_accounts (address, account);

CREATE TABLE known_account_tombstones (
    account     TEXT COLLATE "C" PRIMARY KEY,
    laid_at     TIMESTAMPTZ NOT NULL
);

CREATE INDEX known_account_tombstones_by_laid_at ON known_account_tombstones (laid_at, account);
