CREATE TABLE project_summaries (
    project     TEXT COLLATE "C" PRIMARY KEY,
    version     BIGINT           NOT NULL,
    name        TEXT             NOT NULL,
    created_at  BIGINT           NOT NULL,
    updated_at  BIGINT           NOT NULL,
    trashed_until BIGINT
);
