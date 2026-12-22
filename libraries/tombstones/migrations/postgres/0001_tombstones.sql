CREATE TABLE tombstones (
    kind     TEXT COLLATE "C" NOT NULL,
    id       TEXT COLLATE "C" NOT NULL,
    laid_at  BIGINT           NOT NULL,
    PRIMARY KEY (kind, id)
);

CREATE INDEX tombstones_by_laid_at ON tombstones (laid_at);
