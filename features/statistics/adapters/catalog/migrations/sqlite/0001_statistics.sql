CREATE TABLE word_counts (
    scene       TEXT    PRIMARY KEY,
    project     TEXT    NOT NULL,
    words       INTEGER NOT NULL,
    version     INTEGER NOT NULL
);

CREATE INDEX word_counts_by_project ON word_counts (project, scene);

CREATE TABLE scenes_in_the_trash (
    scene        TEXT PRIMARY KEY,
    in_the_trash INTEGER NOT NULL,
    version      INTEGER NOT NULL
);
