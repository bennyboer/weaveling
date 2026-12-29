CREATE TABLE known_trash (
    kind          TEXT COLLATE "C" NOT NULL,
    id            TEXT COLLATE "C" NOT NULL,
    in_the_trash  BOOLEAN          NOT NULL,
    version       BIGINT           NOT NULL,
    PRIMARY KEY (kind, id)
);
