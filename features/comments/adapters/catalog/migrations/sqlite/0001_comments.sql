CREATE TABLE comments (
    comment TEXT PRIMARY KEY,
    project TEXT NOT NULL,
    subject_kind TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    place_kind TEXT,
    place_id TEXT,
    about TEXT NOT NULL,
    -- 'members', seen by the project, 'readers', which the authors write for every reader of a copy,
    -- or 'private', seen by its writer alone.
    visibility TEXT NOT NULL,
    -- NULL once the piece was erased, keeping its place without its words.
    text TEXT,
    -- 'account', 'guest', 'local' or 'system'; the id is empty for local and the system, which have none.
    written_by_kind TEXT NOT NULL,
    written_by_id TEXT NOT NULL,
    written_at INTEGER NOT NULL,
    submitted_at INTEGER,
    edited INTEGER NOT NULL,
    done INTEGER NOT NULL,
    -- Whether it lies in the project's trash, kept to be restored; it keeps its place only while replies wait on it.
    in_the_trash INTEGER NOT NULL
);

-- Listed a page at a time in the order they were submitted, by project, by subject or by place.
CREATE INDEX comments_by_project ON comments (project, submitted_at, written_at, comment);
CREATE INDEX comments_by_subject ON comments (subject_kind, subject_id, submitted_at, written_at, comment);
CREATE INDEX comments_by_place ON comments (place_kind, place_id, submitted_at, written_at, comment);
CREATE INDEX comments_by_writer ON comments (written_by_kind, written_by_id, written_at, comment);

-- Each giver's first piece submitted on the work in a project, found without reading their others nor their replies.
CREATE INDEX comments_firsts_by_giver ON comments (project, written_by_kind, written_by_id, submitted_at, written_at, comment)
    WHERE submitted_at IS NOT NULL AND subject_kind <> 'comment';

-- What is pending, counted without reading what is done, nor the replies, which are never pending,
-- nor the comments for the readers, which are the authors' own; a comment for its writer alone is pending for them.
CREATE INDEX comments_pending_by_place ON comments (project, place_kind, place_id)
    WHERE submitted_at IS NOT NULL AND NOT done AND NOT in_the_trash AND visibility <> 'readers' AND subject_kind <> 'comment';
CREATE INDEX comments_pending_by_subject ON comments (subject_kind, subject_id)
    WHERE submitted_at IS NOT NULL AND NOT done AND NOT in_the_trash AND visibility <> 'readers';

-- Whoever gave comments in a project, with their first piece submitted, so they are listed without reading all of it.
CREATE TABLE givers (
    project TEXT NOT NULL,
    giver_kind TEXT NOT NULL,
    giver_id TEXT NOT NULL,
    submitted_at INTEGER NOT NULL,
    written_at INTEGER NOT NULL,
    comment TEXT NOT NULL,
    PRIMARY KEY (project, giver_kind, giver_id)
);

CREATE INDEX givers_in_order ON givers (project, submitted_at, written_at, comment);

-- Writers who are gone, so a piece of theirs heard of after their pieces were swept is settled as they asked.
CREATE TABLE writer_tombstones (
    writer_kind TEXT NOT NULL,
    writer_id TEXT NOT NULL,
    -- 'erase' or 'keep': what they asked to become of the comments they submitted.
    with_their_comments TEXT NOT NULL,
    laid_at INTEGER NOT NULL,
    PRIMARY KEY (writer_kind, writer_id)
);

CREATE INDEX gone_writers_by_laid_at ON writer_tombstones (laid_at);

-- The closing at which each closed reading copy's drafts were dropped, beside known_reading_copies.
CREATE TABLE reading_copy_drafts_dropped (
    reading_copy TEXT PRIMARY KEY,
    closed_at INTEGER NOT NULL
);

-- Each work's sections in reading order, as JSON of their ids, depths and scenes, at the outline's version.
CREATE TABLE outlines (
    project TEXT PRIMARY KEY,
    sections TEXT NOT NULL,
    version INTEGER NOT NULL
);

CREATE TABLE guest_names (
    guest TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version INTEGER NOT NULL
);

CREATE TABLE known_project_guests (
    known TEXT PRIMARY KEY,
    mentions_by_mail INTEGER NOT NULL,
    known_since INTEGER NOT NULL,
    version INTEGER NOT NULL
);

CREATE TABLE known_project_guest_guests (
    guest TEXT PRIMARY KEY,
    known TEXT NOT NULL,
    -- Since when, and at which version of whom the project knows them, the guest was last told joined or let go of.
    known_since INTEGER NOT NULL,
    version INTEGER NOT NULL,
    let_go INTEGER NOT NULL
);

CREATE INDEX known_project_guest_guests_by_known ON known_project_guest_guests (known);

CREATE TABLE watches (
    account TEXT NOT NULL,
    subject_kind TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    PRIMARY KEY (account, subject_kind, subject_id)
);

CREATE INDEX watches_by_subject ON watches (subject_kind, subject_id);

-- Drafts begun on a reading copy not heard of yet, found by their copy once it is heard of, and by their age once it never is.
CREATE TABLE pending_drafts (
    draft TEXT PRIMARY KEY,
    reading_copy TEXT NOT NULL,
    about TEXT NOT NULL,
    visibility TEXT NOT NULL,
    text TEXT NOT NULL,
    written_by_kind TEXT NOT NULL,
    written_by_id TEXT NOT NULL,
    written_at INTEGER NOT NULL
);

CREATE INDEX pending_drafts_by_copy ON pending_drafts (reading_copy, written_at, draft);
CREATE INDEX pending_drafts_by_age ON pending_drafts (written_at, draft);
