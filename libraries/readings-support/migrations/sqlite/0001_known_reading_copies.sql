CREATE TABLE known_reading_copies (
    copy          TEXT    PRIMARY KEY,
    project       TEXT    NOT NULL,
    name          TEXT,
    name_version  INTEGER,
    open_until    INTEGER,
    open_version  INTEGER
);

CREATE INDEX known_reading_copies_by_open_until ON known_reading_copies (open_until)
    WHERE open_until IS NOT NULL;
