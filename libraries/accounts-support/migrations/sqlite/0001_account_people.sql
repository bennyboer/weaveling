CREATE TABLE account_people (
    account           TEXT    PRIMARY KEY,
    name              TEXT,
    email             TEXT,
    language          TEXT,
    language_version  INTEGER
);

CREATE UNIQUE INDEX account_people_by_email ON account_people (email);

CREATE TABLE account_tombstones (
    account  TEXT    PRIMARY KEY,
    laid_at  INTEGER NOT NULL
);

CREATE INDEX account_tombstones_by_laid_at ON account_tombstones (laid_at);
