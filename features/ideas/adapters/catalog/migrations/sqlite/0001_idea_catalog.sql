CREATE TABLE idea_summaries (
    idea        TEXT    PRIMARY KEY,
    version     INTEGER NOT NULL,
    project     TEXT    NOT NULL,
    title       TEXT    NOT NULL,
    in_the_trash INTEGER NOT NULL
);

CREATE INDEX idea_summaries_by_project ON idea_summaries (project, idea DESC);
