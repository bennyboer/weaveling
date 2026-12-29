CREATE TABLE scene_catalog (
    scene          TEXT COLLATE "C" PRIMARY KEY,
    project        TEXT COLLATE "C" NOT NULL,
    title          TEXT             NOT NULL DEFAULT '',
    title_version  BIGINT           NOT NULL DEFAULT 0,
    opening        TEXT             NOT NULL DEFAULT '',
    opening_version BIGINT NOT NULL DEFAULT 0,
    in_the_trash   BOOLEAN          NOT NULL DEFAULT FALSE,
    trash_version  BIGINT           NOT NULL DEFAULT 0
);

CREATE INDEX scene_catalog_by_project ON scene_catalog (project, scene);

CREATE TABLE quotation_restyling_tasks (
    project        TEXT COLLATE "C" PRIMARY KEY,
    latest_change  BIGINT           NOT NULL,
    total          BIGINT           NOT NULL DEFAULT 0,
    done           BIGINT           NOT NULL DEFAULT 0,
    finished       BOOLEAN          NOT NULL DEFAULT FALSE,
    cursor         TEXT COLLATE "C"
);
