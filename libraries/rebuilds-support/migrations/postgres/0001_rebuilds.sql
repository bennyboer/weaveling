CREATE TABLE rebuilds (
    list      TEXT COLLATE "C" PRIMARY KEY,
    run       JSONB            NOT NULL
);
