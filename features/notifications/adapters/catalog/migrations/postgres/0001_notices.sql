CREATE TABLE notices (
    notice           TEXT COLLATE "C" PRIMARY KEY,
    version          BIGINT           NOT NULL,
    account          TEXT COLLATE "C",
    project          TEXT COLLATE "C",
    subject_kind     TEXT COLLATE "C",
    subject_id       TEXT COLLATE "C",
    about            JSONB            NOT NULL,
    channels         JSONB            NOT NULL,
    noted_at         TIMESTAMPTZ      NOT NULL,
    dismissed_at     TIMESTAMPTZ
);

CREATE INDEX notices_open_by_account ON notices (account, noted_at DESC, notice DESC)
    WHERE dismissed_at IS NULL;

CREATE INDEX notices_by_subject ON notices (subject_kind, subject_id)
    WHERE subject_id IS NOT NULL;


CREATE TABLE people (
    account          TEXT COLLATE "C" PRIMARY KEY,
    name             TEXT             NOT NULL,
    email            TEXT COLLATE "C" NOT NULL
);

CREATE UNIQUE INDEX people_by_email ON people (email);

CREATE TABLE account_languages (
    account          TEXT COLLATE "C" PRIMARY KEY,
    version          BIGINT           NOT NULL,
    language         TEXT             NOT NULL
);

CREATE TABLE project_names (
    project          TEXT COLLATE "C" PRIMARY KEY,
    version          BIGINT           NOT NULL,
    name             TEXT             NOT NULL
);

CREATE TABLE project_tombstones (
    project          TEXT COLLATE "C" PRIMARY KEY,
    laid_at          TIMESTAMPTZ      NOT NULL
);

CREATE INDEX project_tombstones_by_laid_at ON project_tombstones (laid_at);

CREATE TABLE notice_tombstones (
    notice           TEXT COLLATE "C" PRIMARY KEY,
    laid_at          TIMESTAMPTZ      NOT NULL
);

CREATE INDEX notice_tombstones_by_laid_at ON notice_tombstones (laid_at);

CREATE TABLE address_key (
    only_one         BOOLEAN          PRIMARY KEY DEFAULT TRUE CHECK (only_one),
    key              BYTEA            NOT NULL
);

CREATE TABLE resubscribed_addresses (
    address          TEXT COLLATE "C" PRIMARY KEY,
    resubscribed_at  TIMESTAMPTZ      NOT NULL
);

CREATE INDEX resubscribed_addresses_by_time ON resubscribed_addresses (resubscribed_at);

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
