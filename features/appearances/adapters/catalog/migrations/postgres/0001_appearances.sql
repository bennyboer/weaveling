CREATE TABLE appearances (
    subject_type  TEXT COLLATE "C" NOT NULL,
    subject_id    TEXT COLLATE "C" NOT NULL,
    place_type    TEXT COLLATE "C" NOT NULL,
    place_id      TEXT COLLATE "C" NOT NULL,
    version       BIGINT           NOT NULL,
    present       BOOLEAN          NOT NULL,

    PRIMARY KEY (subject_type, subject_id, place_type, place_id)
);

CREATE INDEX appearances_by_place ON appearances (place_type, place_id);

CREATE TABLE subject_projects (
    subject_type  TEXT COLLATE "C" NOT NULL,
    subject_id    TEXT COLLATE "C" NOT NULL,
    project       TEXT COLLATE "C" NOT NULL,
    gone          BOOLEAN          NOT NULL DEFAULT FALSE,

    PRIMARY KEY (subject_type, subject_id)
);

CREATE TABLE place_projects (
    place_type  TEXT COLLATE "C" NOT NULL,
    place_id    TEXT COLLATE "C" NOT NULL,
    project     TEXT COLLATE "C" NOT NULL,

    PRIMARY KEY (place_type, place_id)
);

CREATE INDEX place_projects_by_project ON place_projects (project);

CREATE TABLE assets_told (
    place_type  TEXT COLLATE "C" NOT NULL,
    place_id    TEXT COLLATE "C" NOT NULL,
    version     BIGINT           NOT NULL,

    PRIMARY KEY (place_type, place_id)
);

CREATE TABLE places_in_the_trash (
    place_type    TEXT COLLATE "C" NOT NULL,
    place_id      TEXT COLLATE "C" NOT NULL,
    in_the_trash  BOOLEAN          NOT NULL,
    version       BIGINT           NOT NULL,

    PRIMARY KEY (place_type, place_id)
);
