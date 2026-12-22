CREATE TABLE notices (
    notice           TEXT COLLATE "C" PRIMARY KEY,
    version          BIGINT           NOT NULL,
    account          TEXT COLLATE "C",
    project          TEXT COLLATE "C",
    subject_kind     TEXT COLLATE "C",
    subject_id       TEXT COLLATE "C",
    about            JSONB            NOT NULL,
    channels         JSONB            NOT NULL,
    noted_at         BIGINT           NOT NULL,
    dismissed_at     BIGINT,
    guest            TEXT COLLATE "C"
);

CREATE INDEX notices_open_by_account ON notices (account, noted_at DESC, notice DESC)
    WHERE dismissed_at IS NULL;

CREATE INDEX notices_by_guest ON notices (guest)
    WHERE guest IS NOT NULL;

CREATE INDEX notices_by_subject ON notices (subject_kind, subject_id)
    WHERE subject_id IS NOT NULL;


CREATE TABLE delivery_claims (
    notice           TEXT COLLATE "C" NOT NULL,
    channel          TEXT COLLATE "C" NOT NULL,
    claimed_at       BIGINT      NOT NULL,
    PRIMARY KEY (notice, channel)
);

CREATE INDEX delivery_claims_by_claimed_at ON delivery_claims (claimed_at);
