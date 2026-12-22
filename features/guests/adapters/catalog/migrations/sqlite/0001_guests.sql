CREATE TABLE guest_invitations (
    invitation       TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    subject_kind     TEXT    NOT NULL,
    subject_id       TEXT    NOT NULL,
    project          TEXT    NOT NULL,
    issued_by        TEXT,
    -- The version of the project's members the issuer's membership was last told at when it was issued.
    issuer_membership_version INTEGER,
    purpose          TEXT,
    token            TEXT    NOT NULL,
    joined           INTEGER NOT NULL,
    at_most          INTEGER,
    asks_password    INTEGER NOT NULL,
    issued_at        TEXT    NOT NULL,
    withdrawn_at     TEXT,
    deleted_at       TEXT,
    email            TEXT,
    meant            TEXT NOT NULL CHECK (meant IN ('anyone', 'address', 'account')),
    account          TEXT,
    -- The known guest it was made for, where one was picked, and whether its address may be told.
    known            TEXT,
    address_told     INTEGER,
    CHECK (
        (meant = 'anyone' AND purpose IS NOT NULL AND email IS NULL)
        OR (meant = 'address' AND email IS NOT NULL AND purpose IS NULL AND at_most IS NULL)
        OR (meant = 'account' AND email IS NULL AND purpose IS NULL AND at_most IS NULL)
    ),
    CHECK ((meant = 'account') = (account IS NOT NULL)),
    CHECK (
        (known IS NULL AND address_told IS NULL)
        OR (meant IN ('address', 'account') AND known IS NOT NULL AND address_told IS NOT NULL)
    )
);

CREATE UNIQUE INDEX guest_invitations_by_token ON guest_invitations (token);

CREATE INDEX guest_invitations_by_subject ON guest_invitations (subject_kind, subject_id)
    WHERE deleted_at IS NULL;

CREATE INDEX guest_invitations_standing_by_issuer ON guest_invitations (project, issued_by)
    WHERE withdrawn_at IS NULL AND deleted_at IS NULL;

CREATE INDEX guest_invitations_withdrawn ON guest_invitations (withdrawn_at)
    WHERE withdrawn_at IS NOT NULL AND deleted_at IS NULL;

CREATE INDEX guest_invitations_deleted ON guest_invitations (deleted_at)
    WHERE deleted_at IS NOT NULL;

CREATE TABLE guest_invitation_tombstones (
    invitation       TEXT    PRIMARY KEY,
    laid_at          TEXT    NOT NULL
);

CREATE INDEX guest_invitation_tombstones_by_laid_at ON guest_invitation_tombstones (laid_at);

-- The accounts that left a project, with the version of the members they last left at.
CREATE TABLE members_gone (
    project          TEXT    NOT NULL,
    account          TEXT    NOT NULL,
    leaving_version  INTEGER NOT NULL,
    laid_at          TEXT    NOT NULL,
    PRIMARY KEY (project, account)
);

CREATE INDEX members_gone_by_laid_at ON members_gone (laid_at);

CREATE TABLE subjects (
    subject_kind     TEXT    NOT NULL,
    subject_id       TEXT    NOT NULL,
    project          TEXT    NOT NULL,
    open_until       TEXT,
    version          INTEGER NOT NULL,
    PRIMARY KEY (subject_kind, subject_id)
);

CREATE INDEX subjects_closing ON subjects (open_until) WHERE open_until IS NOT NULL;

CREATE TABLE subject_tombstones (
    subject_kind     TEXT    NOT NULL,
    subject_id       TEXT    NOT NULL,
    laid_at          TEXT    NOT NULL,
    PRIMARY KEY (subject_kind, subject_id)
);

CREATE INDEX subject_tombstones_by_laid_at ON subject_tombstones (laid_at);

CREATE TABLE subject_names (
    subject_kind     TEXT    NOT NULL,
    subject_id       TEXT    NOT NULL,
    name             TEXT    NOT NULL,
    version          INTEGER NOT NULL,
    PRIMARY KEY (subject_kind, subject_id)
);

CREATE TABLE project_names (
    project          TEXT    PRIMARY KEY,
    name             TEXT             NOT NULL,
    version          INTEGER NOT NULL
);

CREATE TABLE project_name_tombstones (
    project          TEXT    PRIMARY KEY,
    laid_at          TEXT    NOT NULL
);

CREATE INDEX project_name_tombstones_by_laid_at ON project_name_tombstones (laid_at);

CREATE TABLE guests (
    guest            TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    invitation       TEXT    NOT NULL,
    subject_kind     TEXT    NOT NULL,
    subject_id       TEXT    NOT NULL,
    project          TEXT    NOT NULL,
    through_purpose  TEXT,
    account          TEXT,
    name             TEXT,
    email            TEXT,
    access_token     TEXT,
    joined_at        TEXT    NOT NULL,
    shut_out_at      TEXT   ,
    shut_out_settled INTEGER NOT NULL DEFAULT 0,
    through_meant    TEXT NOT NULL CHECK (through_meant IN ('anyone', 'address', 'account')),
    through_email    TEXT,
    CHECK ((account IS NULL) = (name IS NOT NULL AND access_token IS NOT NULL)),
    CHECK (
        (through_meant = 'anyone' AND through_purpose IS NOT NULL AND through_email IS NULL)
        OR (through_meant = 'address' AND through_email IS NOT NULL AND through_purpose IS NULL)
        OR (through_meant = 'account' AND through_email IS NULL AND through_purpose IS NULL)
    )
);

CREATE UNIQUE INDEX guests_by_access_token ON guests (access_token);

CREATE INDEX guests_by_invitation ON guests (invitation, email);

CREATE INDEX guests_by_account ON guests (account, joined_at) WHERE account IS NOT NULL;

CREATE INDEX guests_by_subject ON guests (subject_kind, subject_id, joined_at);

CREATE TABLE guest_tombstones (
    guest            TEXT    PRIMARY KEY,
    laid_at          TEXT    NOT NULL
);

CREATE INDEX guest_tombstones_by_laid_at ON guest_tombstones (laid_at);

CREATE TABLE guest_sessions (
    digest           TEXT    PRIMARY KEY,
    guest            TEXT    NOT NULL,
    begun_at         TEXT    NOT NULL,
    runs_until       TEXT    NOT NULL
);

CREATE INDEX guest_sessions_by_runs_until ON guest_sessions (runs_until);
CREATE INDEX guest_sessions_by_guest ON guest_sessions (guest);

CREATE TABLE known_project_guests (
    known             TEXT PRIMARY KEY,
    version           BIGINT NOT NULL,
    project           TEXT NOT NULL,
    account           TEXT,
    email             TEXT,
    name              TEXT,
    subjects          TEXT NOT NULL,
    invited_address   TEXT,
    with_guests       INTEGER NOT NULL,
    reachable         INTEGER NOT NULL,
    last_contacted_at TEXT NOT NULL
);

CREATE INDEX known_project_guests_reachable ON known_project_guests (project, last_contacted_at)
    WHERE reachable = 1;

CREATE INDEX known_project_guests_guestless ON known_project_guests (last_contacted_at)
    WHERE with_guests = 0;

CREATE TABLE known_project_guest_tombstones (
    known             TEXT PRIMARY KEY,
    laid_at           TEXT NOT NULL
);

CREATE INDEX known_project_guest_tombstones_by_laid_at ON known_project_guest_tombstones (laid_at);

CREATE TABLE pending_guest_invitations (
    pending           TEXT PRIMARY KEY,
    subject_kind      TEXT NOT NULL,
    subject           TEXT NOT NULL,
    asked_by          TEXT NOT NULL,
    emails            TEXT NOT NULL,
    known             TEXT NOT NULL,
    password          TEXT,
    language          TEXT NOT NULL,
    asked_at          TEXT NOT NULL
);

CREATE INDEX pending_guest_invitations_by_subject
    ON pending_guest_invitations (subject_kind, subject, asked_at);
CREATE INDEX pending_guest_invitations_by_asked_at ON pending_guest_invitations (asked_at);
