CREATE TABLE trash_list (
    kind        TEXT    NOT NULL,
    id          TEXT    NOT NULL,
    project     TEXT    NOT NULL,
    version     INTEGER NOT NULL,
    title       TEXT,
    deleted_by  TEXT,
    trashed_at  INTEGER,
    kept_until  INTEGER,
    reading_copy TEXT,
    reply       BOOLEAN,
    replies     INTEGER,
    private     BOOLEAN,
    PRIMARY KEY (kind, id)
);

CREATE INDEX trash_list_by_project ON trash_list (project, trashed_at DESC);
