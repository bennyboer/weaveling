CREATE TABLE trash_list (
    kind        TEXT    NOT NULL,
    id          TEXT    NOT NULL,
    project     TEXT    NOT NULL,
    version     INTEGER NOT NULL,
    title       TEXT,
    deleted_by  TEXT,
    trashed_at  INTEGER,
    kept_until  INTEGER,
    private     BOOLEAN,
    taken_along INTEGER,
    within_kind TEXT,
    within_id   TEXT,
    PRIMARY KEY (kind, id)
);

CREATE INDEX trash_list_by_project ON trash_list (project, trashed_at DESC);
