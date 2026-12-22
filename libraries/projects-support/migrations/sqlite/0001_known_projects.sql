CREATE TABLE known_projects (
    project        TEXT    PRIMARY KEY,
    name           TEXT,
    name_version   INTEGER,
    in_the_trash   BOOLEAN,
    trash_version  INTEGER
);
