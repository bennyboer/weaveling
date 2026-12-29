CREATE TABLE scene_texts (
    scene    TEXT COLLATE "C" PRIMARY KEY,
    version  BIGINT           NOT NULL,
    blocks   TEXT             NOT NULL
);

CREATE TABLE scenes_in_the_trash (
    scene         TEXT COLLATE "C" PRIMARY KEY,
    in_the_trash  BOOLEAN          NOT NULL,
    version       BIGINT           NOT NULL
);

CREATE TABLE books (
    project          TEXT COLLATE "C" PRIMARY KEY,
    title            TEXT,
    title_version    BIGINT,
    language         TEXT,
    language_version BIGINT,
    sections         TEXT,
    outline_version  BIGINT
);

CREATE TABLE reading_copies (
    copy          TEXT COLLATE "C" PRIMARY KEY,
    project       TEXT COLLATE "C" NOT NULL,
    name          TEXT             NOT NULL,
    made_by_kind  TEXT             NOT NULL,
    made_by       TEXT COLLATE "C",
    made_at       BIGINT           NOT NULL,
    extent        TEXT             NOT NULL,
    extent_count  BIGINT,
    open_until    BIGINT,
    deleted_on    BIGINT
);

CREATE INDEX reading_copies_by_project_newest ON reading_copies (project, made_at DESC, copy DESC);
CREATE INDEX reading_copies_by_deletion ON reading_copies (deleted_on, copy);
CREATE INDEX reading_copies_by_maker ON reading_copies (made_by_kind, made_by);

CREATE TABLE reading_copy_contents (
    copy      TEXT COLLATE "C" PRIMARY KEY,
    project   TEXT COLLATE "C" NOT NULL,
    contents  TEXT             NOT NULL
);

CREATE INDEX reading_copy_contents_by_project ON reading_copy_contents (project);
