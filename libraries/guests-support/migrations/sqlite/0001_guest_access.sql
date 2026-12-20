CREATE TABLE guest_access (
    subject_kind  TEXT NOT NULL,
    subject_id    TEXT NOT NULL,
    guest_kind    TEXT NOT NULL,
    guest_id      TEXT NOT NULL,
    version       INTEGER NOT NULL,
    let_in        INTEGER NOT NULL,
    PRIMARY KEY (subject_kind, subject_id, guest_kind, guest_id)
);

CREATE INDEX guest_access_by_guest ON guest_access (guest_kind, guest_id, subject_kind, subject_id);

CREATE TABLE guest_access_gone (
    subject_kind  TEXT NOT NULL,
    subject_id    TEXT NOT NULL,
    laid_at       TEXT NOT NULL,
    PRIMARY KEY (subject_kind, subject_id)
);

CREATE INDEX guest_access_gone_by_laid_at ON guest_access_gone (laid_at);

CREATE TABLE guest_access_forgotten (
    subject_kind  TEXT NOT NULL,
    subject_id    TEXT NOT NULL,
    guest_kind    TEXT NOT NULL,
    guest_id      TEXT NOT NULL,
    forgotten_at  TEXT NOT NULL,
    PRIMARY KEY (subject_kind, subject_id, guest_kind, guest_id)
);

CREATE INDEX guest_access_forgotten_by_forgotten_at ON guest_access_forgotten (forgotten_at);
