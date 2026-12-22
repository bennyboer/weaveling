CREATE TABLE invitation_summaries (
    invitation       TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    email            TEXT    NOT NULL,
    issued_by        TEXT,
    issued_at        INTEGER NOT NULL,
    until            INTEGER NOT NULL,
    outcome          TEXT    NOT NULL,
    declined_for     TEXT,
    project          TEXT,
    project_role     TEXT,
    retire_after     INTEGER NOT NULL,
    digest           TEXT    NOT NULL,
    -- The account it was made for, where the inviter picked it by its name; its address is then never told.
    for_account      TEXT
);

CREATE INDEX invitation_summaries_by_project ON invitation_summaries (project, invitation);

CREATE INDEX invitation_summaries_by_email ON invitation_summaries (email, invitation);

CREATE UNIQUE INDEX invitation_summaries_by_digest ON invitation_summaries (digest);

CREATE TABLE token_key (
    only_one         INTEGER PRIMARY KEY CHECK (only_one = 1),
    key              BLOB    NOT NULL
);
