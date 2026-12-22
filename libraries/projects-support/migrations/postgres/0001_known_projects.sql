CREATE TABLE known_projects (
    project        TEXT COLLATE "C" PRIMARY KEY,
    name           TEXT,
    name_version   BIGINT,
    in_the_trash   BOOLEAN,
    trash_version  BIGINT
);
