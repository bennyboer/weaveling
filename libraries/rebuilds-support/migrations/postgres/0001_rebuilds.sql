CREATE TABLE rebuilds (
    list      TEXT COLLATE "C" PRIMARY KEY,
    changes   BIGINT           NOT NULL,
    run       JSONB            NOT NULL
);
