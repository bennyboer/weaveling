CREATE TABLE guest_access (
    subject_kind  TEXT COLLATE "C" NOT NULL,
    subject_id    TEXT COLLATE "C" NOT NULL,
    guest_kind    TEXT COLLATE "C" NOT NULL,
    guest_id      TEXT COLLATE "C" NOT NULL,
    version       BIGINT           NOT NULL,
    let_in        BOOLEAN          NOT NULL,
    PRIMARY KEY (subject_kind, subject_id, guest_kind, guest_id)
);

CREATE INDEX guest_access_by_guest ON guest_access (guest_kind, guest_id, subject_kind, subject_id);

CREATE TABLE guest_access_gone (
    subject_kind  TEXT COLLATE "C" NOT NULL,
    subject_id    TEXT COLLATE "C" NOT NULL,
    laid_at       TIMESTAMPTZ      NOT NULL,
    PRIMARY KEY (subject_kind, subject_id)
);

CREATE INDEX guest_access_gone_by_laid_at ON guest_access_gone (laid_at);

CREATE TABLE guest_access_forgotten (
    subject_kind  TEXT COLLATE "C" NOT NULL,
    subject_id    TEXT COLLATE "C" NOT NULL,
    guest_kind    TEXT COLLATE "C" NOT NULL,
    guest_id      TEXT COLLATE "C" NOT NULL,
    forgotten_at  TIMESTAMPTZ      NOT NULL,
    PRIMARY KEY (subject_kind, subject_id, guest_kind, guest_id)
);

CREATE INDEX guest_access_forgotten_by_forgotten_at ON guest_access_forgotten (forgotten_at);
