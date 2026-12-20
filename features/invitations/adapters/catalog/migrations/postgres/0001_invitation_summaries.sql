CREATE TABLE invitation_summaries (
    invitation       TEXT COLLATE "C" PRIMARY KEY,
    version          BIGINT           NOT NULL,
    email            TEXT             NOT NULL,
    issued_by        TEXT COLLATE "C",
    issued_at        TIMESTAMPTZ      NOT NULL,
    until            TIMESTAMPTZ      NOT NULL,
    outcome          TEXT             NOT NULL,
    declined_for     TEXT,
    project          TEXT COLLATE "C",
    project_role     TEXT,
    retire_after     TIMESTAMPTZ      NOT NULL,
    digest           TEXT COLLATE "C" NOT NULL,
    -- The account it was made for, where the inviter picked it by its name; its address is then never told.
    for_account      TEXT COLLATE "C"
);

CREATE INDEX invitation_summaries_by_project ON invitation_summaries (project, invitation);

CREATE INDEX invitation_summaries_by_email ON invitation_summaries (email, invitation);

CREATE UNIQUE INDEX invitation_summaries_by_digest ON invitation_summaries (digest);

CREATE TABLE people (
    account          TEXT COLLATE "C" PRIMARY KEY,
    name             TEXT             NOT NULL,
    email            TEXT             NOT NULL
);

CREATE TABLE project_names (
    project          TEXT COLLATE "C" PRIMARY KEY,
    version          BIGINT           NOT NULL,
    name             TEXT             NOT NULL
);

CREATE TABLE project_trash (
    project          TEXT COLLATE "C" PRIMARY KEY,
    version          BIGINT  NOT NULL,
    in_the_trash     BOOLEAN NOT NULL
);

CREATE TABLE project_tombstones (
    project          TEXT COLLATE "C" PRIMARY KEY,
    laid_at          TIMESTAMPTZ      NOT NULL
);

CREATE INDEX project_tombstones_by_laid_at ON project_tombstones (laid_at);

CREATE TABLE invitation_tombstones (
    invitation       TEXT COLLATE "C" PRIMARY KEY,
    laid_at          TIMESTAMPTZ      NOT NULL
);

CREATE INDEX invitation_tombstones_by_laid_at ON invitation_tombstones (laid_at);

CREATE TABLE token_key (
    only_one         BOOLEAN          PRIMARY KEY DEFAULT TRUE CHECK (only_one),
    key              BYTEA            NOT NULL
);
