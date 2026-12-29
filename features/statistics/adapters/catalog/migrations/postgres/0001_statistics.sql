CREATE TABLE word_counts (
    scene       TEXT COLLATE "C" PRIMARY KEY,
    project     TEXT COLLATE "C" NOT NULL,
    words       BIGINT           NOT NULL,
    version     BIGINT           NOT NULL
);

CREATE INDEX word_counts_by_project ON word_counts (project, scene);
