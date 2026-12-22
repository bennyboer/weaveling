CREATE TABLE account_people (
    account           TEXT COLLATE "C" PRIMARY KEY,
    name              TEXT,
    email             TEXT COLLATE "C",
    language          TEXT,
    language_version  BIGINT
);

CREATE UNIQUE INDEX account_people_by_email ON account_people (email);

CREATE TABLE account_tombstones (
    account  TEXT COLLATE "C" PRIMARY KEY,
    laid_at  BIGINT           NOT NULL
);

CREATE INDEX account_tombstones_by_laid_at ON account_tombstones (laid_at);
