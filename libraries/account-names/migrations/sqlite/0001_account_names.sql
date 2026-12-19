CREATE TABLE account_names (
    account  TEXT    PRIMARY KEY,
    name     TEXT    NOT NULL
);

CREATE TABLE account_name_tombstones (
    account  TEXT    PRIMARY KEY,
    laid_at  INTEGER NOT NULL
);

CREATE INDEX account_name_tombstones_by_laid_at ON account_name_tombstones (laid_at);
