CREATE TABLE account_email_addresses (
    email       TEXT PRIMARY KEY,
    account     TEXT NOT NULL,
    claimed_at  INTEGER NOT NULL
);

CREATE TABLE account_passwords (
    account        TEXT PRIMARY KEY,
    password_hash  TEXT NOT NULL
);

CREATE TABLE account_codes (
    account  TEXT    NOT NULL,
    purpose  TEXT    NOT NULL,
    digest   TEXT    NOT NULL,
    until    INTEGER NOT NULL,
    tried    INTEGER NOT NULL,
    PRIMARY KEY (account, purpose)
);

CREATE INDEX account_codes_by_until ON account_codes (until);

CREATE TABLE account_sessions (
    digest   TEXT PRIMARY KEY,
    account  TEXT NOT NULL,
    stage    TEXT NOT NULL,
    begun    INTEGER NOT NULL,
    until    INTEGER NOT NULL
);

CREATE INDEX account_sessions_by_until ON account_sessions (until);
CREATE INDEX account_sessions_by_account ON account_sessions (account, begun);

CREATE TABLE account_operator_code (
    single   BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (single),
    digest   TEXT NOT NULL,
    held_for TEXT
);

CREATE TABLE account_operators (
    account  TEXT PRIMARY KEY
);

CREATE TABLE account_invitation_tickets (
    invitation  TEXT    PRIMARY KEY,
    digest      TEXT    UNIQUE,
    email       TEXT,
    until       INTEGER,
    project     TEXT,
    by_an_operator BOOLEAN NOT NULL DEFAULT FALSE,
    ended       BOOLEAN NOT NULL DEFAULT FALSE,
    -- Set once the invitation is retired: the row is then only a tombstone, its address erased.
    retired_at  INTEGER
);

CREATE INDEX retired_invitation_tickets_by_retired_at ON account_invitation_tickets (retired_at)
    WHERE retired_at IS NOT NULL;

CREATE TABLE account_totps (
    account              TEXT PRIMARY KEY,
    secret_in_use        BLOB,
    last_step            INTEGER,
    secret_being_set_up  BLOB
);

CREATE TABLE account_recovery_codes (
    account    TEXT NOT NULL,
    code_hash  TEXT NOT NULL,
    PRIMARY KEY (account, code_hash)
);

CREATE TABLE account_key_credentials (
    account        TEXT NOT NULL,
    key            TEXT NOT NULL,
    credential_id  BLOB NOT NULL UNIQUE,
    written        TEXT NOT NULL,
    PRIMARY KEY (account, key)
);

CREATE TABLE account_second_steps (
    account           TEXT PRIMARY KEY,
    answered_last_by  TEXT NOT NULL
);

CREATE TABLE account_key_ceremonies (
    account   TEXT    NOT NULL,
    kind      TEXT    NOT NULL,
    owing     TEXT,
    written   TEXT    NOT NULL,
    begun_at  INTEGER NOT NULL,
    PRIMARY KEY (account, kind)
);

CREATE INDEX account_key_ceremonies_by_begun_at ON account_key_ceremonies (begun_at);

CREATE TABLE account_passkey_sign_ins_used (
    sign_in   TEXT    PRIMARY KEY,
    begun_at  INTEGER NOT NULL
);

CREATE INDEX account_passkey_sign_ins_used_by_begun_at ON account_passkey_sign_ins_used (begun_at);
