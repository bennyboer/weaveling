CREATE TABLE word_counts (
    scene       TEXT COLLATE "C" PRIMARY KEY,
    project     TEXT COLLATE "C" NOT NULL,
    words       BIGINT           NOT NULL,
    version     BIGINT           NOT NULL
);

CREATE INDEX word_counts_by_project ON word_counts (project, scene);

CREATE TABLE scenes_in_the_trash (
    scene        TEXT COLLATE "C" PRIMARY KEY,
    in_the_trash BOOLEAN NOT NULL,
    version      BIGINT           NOT NULL
);
