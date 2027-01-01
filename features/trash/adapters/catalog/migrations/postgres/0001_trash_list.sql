CREATE TABLE trash_list (
    kind        TEXT COLLATE "C" NOT NULL,
    id          TEXT COLLATE "C" NOT NULL,
    project     TEXT COLLATE "C" NOT NULL,
    version     BIGINT           NOT NULL,
    title       TEXT,
    deleted_by  TEXT COLLATE "C",
    trashed_at  BIGINT,
    kept_until  BIGINT,
    reading_copy TEXT COLLATE "C",
    reply       BOOLEAN,
    replies     BIGINT,
    private     BOOLEAN,
    PRIMARY KEY (kind, id)
);

CREATE INDEX trash_list_by_project ON trash_list (project, trashed_at DESC);
