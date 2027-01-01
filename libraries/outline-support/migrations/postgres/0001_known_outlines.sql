CREATE TABLE known_outlines (
    project   TEXT COLLATE "C" PRIMARY KEY,
    sections  TEXT   NOT NULL,
    version   BIGINT NOT NULL
);
