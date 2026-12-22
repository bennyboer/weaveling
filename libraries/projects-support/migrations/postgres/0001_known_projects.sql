CREATE TABLE known_projects (
    project        TEXT COLLATE "C" PRIMARY KEY,
    name           TEXT,
    name_version   BIGINT,
    in_the_trash   BOOLEAN,
    trash_version  BIGINT
);

CREATE TABLE project_tombstones (
    project  TEXT COLLATE "C" PRIMARY KEY,
    laid_at  BIGINT           NOT NULL
);

CREATE INDEX project_tombstones_by_laid_at ON project_tombstones (laid_at);
