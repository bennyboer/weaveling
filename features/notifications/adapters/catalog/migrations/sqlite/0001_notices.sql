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
    dismissed_at     TEXT,
    guest            TEXT
);

CREATE INDEX notices_open_by_account ON notices (account, noted_at DESC, notice DESC)
    WHERE dismissed_at IS NULL;

CREATE INDEX notices_by_guest ON notices (guest)
    WHERE guest IS NOT NULL;

CREATE INDEX notices_by_subject ON notices (subject_kind, subject_id)
    WHERE subject_id IS NOT NULL;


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

CREATE TABLE subject_tombstones (
    subject_kind     TEXT    NOT NULL,
    subject_id       TEXT    NOT NULL,
    laid_at          TEXT    NOT NULL,
    PRIMARY KEY (subject_kind, subject_id)
);

CREATE INDEX subject_tombstones_by_laid_at ON subject_tombstones (laid_at);
