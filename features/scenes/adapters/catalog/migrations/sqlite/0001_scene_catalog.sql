CREATE TABLE scene_catalog (
    scene          TEXT    PRIMARY KEY,
    project        TEXT    NOT NULL,
    title          TEXT    NOT NULL DEFAULT '',
    title_version  INTEGER NOT NULL DEFAULT 0,
    opening        TEXT    NOT NULL DEFAULT '',
    opening_version INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX scene_catalog_by_project ON scene_catalog (project, scene);

CREATE TABLE scene_tombstones (
    scene    TEXT    PRIMARY KEY,
    laid_at  INTEGER NOT NULL
);

CREATE INDEX scene_catalog_gone_by_laid_at ON scene_tombstones (laid_at);

CREATE TABLE project_tombstones (
    project  TEXT    PRIMARY KEY,
    laid_at  INTEGER NOT NULL
);

CREATE INDEX project_tombstones_by_laid_at ON project_tombstones (laid_at);

CREATE TABLE quotation_restyling_tasks (
    project        TEXT    PRIMARY KEY,
    latest_change  INTEGER NOT NULL,
    total          INTEGER NOT NULL DEFAULT 0,
    done           INTEGER NOT NULL DEFAULT 0,
    finished       INTEGER NOT NULL DEFAULT 0,
    cursor         TEXT
);
