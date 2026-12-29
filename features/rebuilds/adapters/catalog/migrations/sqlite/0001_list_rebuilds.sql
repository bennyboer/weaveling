CREATE TABLE list_rebuilds (
    list     TEXT    PRIMARY KEY,
    feature  TEXT    NOT NULL,
    running  INTEGER NOT NULL,
    changes  INTEGER NOT NULL,
    rebuild  TEXT    NOT NULL
);
