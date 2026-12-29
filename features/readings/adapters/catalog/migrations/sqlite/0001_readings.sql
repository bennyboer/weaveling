CREATE TABLE scene_texts (
    scene    TEXT    PRIMARY KEY,
    version  INTEGER NOT NULL,
    blocks   TEXT    NOT NULL
);

CREATE TABLE scenes_in_the_trash (
    scene         TEXT    PRIMARY KEY,
    in_the_trash  INTEGER NOT NULL,
    version       INTEGER NOT NULL
);

CREATE TABLE books (
    project          TEXT    PRIMARY KEY,
    title            TEXT,
    title_version    INTEGER,
    language         TEXT,
    language_version INTEGER,
    sections         TEXT,
    outline_version  INTEGER
);

CREATE TABLE reading_copies (
    copy          TEXT    PRIMARY KEY,
    project       TEXT    NOT NULL,
    name          TEXT    NOT NULL,
    made_by_kind  TEXT    NOT NULL,
    made_by       TEXT,
    made_at       INTEGER NOT NULL,
    extent        TEXT    NOT NULL,
    extent_count  INTEGER,
    open_until    INTEGER,
    deleted_on    INTEGER
);

CREATE INDEX reading_copies_by_project_newest ON reading_copies (project, made_at DESC, copy DESC);
CREATE INDEX reading_copies_by_deletion ON reading_copies (deleted_on, copy);
CREATE INDEX reading_copies_by_maker ON reading_copies (made_by_kind, made_by);

CREATE TABLE reading_copy_contents (
    copy      TEXT    PRIMARY KEY,
    project   TEXT    NOT NULL,
    contents  TEXT    NOT NULL
);

CREATE INDEX reading_copy_contents_by_project ON reading_copy_contents (project);
