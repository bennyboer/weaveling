CREATE TABLE known_projects (
    project        TEXT    PRIMARY KEY,
    name           TEXT,
    name_version   INTEGER,
    in_the_trash   BOOLEAN,
    trash_version  INTEGER
);

CREATE TABLE project_tombstones (
    project  TEXT    PRIMARY KEY,
    laid_at  INTEGER NOT NULL
);

CREATE INDEX project_tombstones_by_laid_at ON project_tombstones (laid_at);
