CREATE TABLE account_people (
    account           TEXT    PRIMARY KEY,
    name              TEXT,
    email             TEXT,
    language          TEXT,
    language_version  INTEGER
);

CREATE UNIQUE INDEX account_people_by_email ON account_people (email);
