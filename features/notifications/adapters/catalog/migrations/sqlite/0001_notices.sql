CREATE TABLE notices (
    notice           TEXT    PRIMARY KEY,
    version          INTEGER NOT NULL,
    account          TEXT,
    project          TEXT,
    subject_kind     TEXT,
    subject_id       TEXT,
    about            TEXT    NOT NULL,
    channels         TEXT    NOT NULL,
    noted_at         INTEGER NOT NULL,
    dismissed_at     INTEGER,
    guest            TEXT
);

CREATE INDEX notices_open_by_account ON notices (account, noted_at DESC, notice DESC)
    WHERE dismissed_at IS NULL;

CREATE INDEX notices_by_guest ON notices (guest)
    WHERE guest IS NOT NULL;

CREATE INDEX notices_by_subject ON notices (subject_kind, subject_id)
    WHERE subject_id IS NOT NULL;


CREATE TABLE delivery_claims (
    notice           TEXT NOT NULL,
    channel          TEXT NOT NULL,
    claimed_at       INTEGER NOT NULL,
    PRIMARY KEY (notice, channel)
);

CREATE INDEX delivery_claims_by_claimed_at ON delivery_claims (claimed_at);
