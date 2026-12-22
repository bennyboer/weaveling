CREATE TABLE tombstones (
    kind     TEXT    NOT NULL,
    id       TEXT    NOT NULL,
    laid_at  INTEGER NOT NULL,
    PRIMARY KEY (kind, id)
);

CREATE INDEX tombstones_by_laid_at ON tombstones (laid_at);
