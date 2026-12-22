CREATE TABLE known_reading_copies (
    copy          TEXT COLLATE "C" PRIMARY KEY,
    project       TEXT COLLATE "C" NOT NULL,
    name          TEXT,
    name_version  BIGINT,
    open_until    BIGINT,
    open_version  BIGINT
);

CREATE INDEX known_reading_copies_by_open_until ON known_reading_copies (open_until)
    WHERE open_until IS NOT NULL;
