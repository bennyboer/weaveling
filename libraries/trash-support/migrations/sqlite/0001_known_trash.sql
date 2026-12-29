CREATE TABLE known_trash (
    kind          TEXT    NOT NULL,
    id            TEXT    NOT NULL,
    in_the_trash  INTEGER NOT NULL,
    version       INTEGER NOT NULL,
    PRIMARY KEY (kind, id)
);
