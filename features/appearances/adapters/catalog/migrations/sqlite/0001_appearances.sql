CREATE TABLE appearances (
    subject_type  TEXT NOT NULL,
    subject_id    TEXT NOT NULL,
    place_type    TEXT NOT NULL,
    place_id      TEXT NOT NULL,
    version       INTEGER NOT NULL,
    present       INTEGER NOT NULL,

    PRIMARY KEY (subject_type, subject_id, place_type, place_id)
);

CREATE INDEX appearances_by_place ON appearances (place_type, place_id);

CREATE TABLE subject_projects (
    subject_type  TEXT NOT NULL,
    subject_id    TEXT NOT NULL,
    project       TEXT NOT NULL,
    gone          INTEGER NOT NULL DEFAULT 0,

    PRIMARY KEY (subject_type, subject_id)
);

CREATE TABLE place_projects (
    place_type  TEXT NOT NULL,
    place_id    TEXT NOT NULL,
    project     TEXT NOT NULL,

    PRIMARY KEY (place_type, place_id)
);

CREATE INDEX place_projects_by_project ON place_projects (project);

CREATE TABLE assets_told (
    place_type  TEXT    NOT NULL,
    place_id    TEXT    NOT NULL,
    version     INTEGER NOT NULL,

    PRIMARY KEY (place_type, place_id)
);

CREATE TABLE places_in_the_trash (
    place_type    TEXT    NOT NULL,
    place_id      TEXT    NOT NULL,
    in_the_trash  INTEGER NOT NULL,
    version       INTEGER NOT NULL,

    PRIMARY KEY (place_type, place_id)
);
