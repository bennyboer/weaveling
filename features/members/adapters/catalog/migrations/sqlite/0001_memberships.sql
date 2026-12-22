CREATE TABLE project_member_lists (
    project          TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL
);

CREATE TABLE memberships (
    project          TEXT    NOT NULL,
    account          TEXT    NOT NULL,
    role             TEXT    NOT NULL,
    PRIMARY KEY (project, account)
);

CREATE INDEX memberships_by_account ON memberships (account, project);

CREATE TABLE leaving_accounts (
    account          TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    until            INTEGER,
    settled_at       INTEGER
);

CREATE INDEX leaving_accounts_by_settled_at ON leaving_accounts (settled_at);

CREATE TABLE pictures (
    account          TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    picture          TEXT,
    settled_at       INTEGER
);

CREATE INDEX pictures_by_settled_at ON pictures (settled_at);
