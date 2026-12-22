CREATE TABLE account_people (
    account           TEXT COLLATE "C" PRIMARY KEY,
    name              TEXT,
    email             TEXT COLLATE "C",
    language          TEXT,
    language_version  BIGINT
);

CREATE UNIQUE INDEX account_people_by_email ON account_people (email);
