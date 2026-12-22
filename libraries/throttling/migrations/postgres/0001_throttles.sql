CREATE TABLE throttles (
    guarded  TEXT COLLATE "C" NOT NULL,
    about    TEXT COLLATE "C" NOT NULL,
    counted  INTEGER NOT NULL,
    last     BIGINT  NOT NULL,
    PRIMARY KEY (guarded, about)
);
