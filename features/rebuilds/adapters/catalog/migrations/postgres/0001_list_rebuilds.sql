CREATE TABLE list_rebuilds (
    list     TEXT COLLATE "C" PRIMARY KEY,
    feature  TEXT COLLATE "C" NOT NULL,
    running  BOOLEAN          NOT NULL,
    changes  BIGINT           NOT NULL,
    rebuild  JSONB            NOT NULL
);
