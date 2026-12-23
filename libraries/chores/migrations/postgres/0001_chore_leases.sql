CREATE TABLE chore_leases (
    lease       TEXT COLLATE "C" PRIMARY KEY,
    held_until  BIGINT           NOT NULL
);
