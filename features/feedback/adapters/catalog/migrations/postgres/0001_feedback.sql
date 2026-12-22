-- Every id is compared byte by byte, so a reply's subject meets the piece it replies to on the index.
CREATE TABLE feedback (
    feedback TEXT COLLATE "C" PRIMARY KEY,
    project TEXT COLLATE "C" NOT NULL,
    subject_kind TEXT NOT NULL,
    subject_id TEXT COLLATE "C" NOT NULL,
    place_kind TEXT,
    place_id TEXT COLLATE "C",
    about TEXT NOT NULL,
    -- 'comment', which the project sees, or 'remark', which the authors leave for every reader of a copy.
    kind TEXT NOT NULL,
    -- NULL once the piece was erased, keeping its place without its words.
    comment TEXT,
    -- 'account', 'guest', 'local' or 'system'; the id is empty for local and the system, which have none.
    written_by_kind TEXT NOT NULL,
    written_by_id TEXT COLLATE "C" NOT NULL,
    written_at BIGINT NOT NULL,
    submitted_at BIGINT,
    edited BOOLEAN NOT NULL,
    done BOOLEAN NOT NULL
);

-- Listed a page at a time in the order they were submitted, by project, by subject or by place.
CREATE INDEX feedback_by_project ON feedback (project, submitted_at, written_at, feedback);
CREATE INDEX feedback_by_subject ON feedback (subject_kind, subject_id, submitted_at, written_at, feedback);
CREATE INDEX feedback_by_place ON feedback (place_kind, place_id, submitted_at, written_at, feedback);
CREATE INDEX feedback_by_writer ON feedback (written_by_kind, written_by_id, written_at, feedback);

-- Each giver's first piece submitted on the work in a project, found without reading their others nor their replies.
CREATE INDEX feedback_firsts_by_giver ON feedback (project, written_by_kind, written_by_id, submitted_at, written_at, feedback)
    WHERE submitted_at IS NOT NULL AND subject_kind <> 'feedback';

-- What is pending, counted without reading what is done, nor the replies, which are never pending,
-- nor the remarks, which are the authors' own.
CREATE INDEX feedback_pending_by_place ON feedback (project, place_kind, place_id)
    WHERE submitted_at IS NOT NULL AND NOT done AND kind = 'comment' AND subject_kind <> 'feedback';
CREATE INDEX feedback_pending_by_subject ON feedback (subject_kind, subject_id)
    WHERE submitted_at IS NOT NULL AND NOT done AND kind = 'comment';

-- Whoever gave feedback in a project, with their first piece submitted, so they are listed without reading all of it.
CREATE TABLE givers (
    project TEXT COLLATE "C" NOT NULL,
    giver_kind TEXT NOT NULL,
    giver_id TEXT COLLATE "C" NOT NULL,
    submitted_at BIGINT NOT NULL,
    written_at BIGINT NOT NULL,
    feedback TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (project, giver_kind, giver_id)
);

CREATE INDEX givers_in_order ON givers (project, submitted_at, written_at, feedback);

-- Writers who are gone, so a piece of theirs heard of after their pieces were swept is settled as they asked.
CREATE TABLE writer_tombstones (
    writer_kind TEXT NOT NULL,
    writer_id TEXT COLLATE "C" NOT NULL,
    -- 'erase' or 'keep': what they asked to become of the comments they submitted.
    with_their_comments TEXT NOT NULL,
    laid_at BIGINT NOT NULL,
    PRIMARY KEY (writer_kind, writer_id)
);

CREATE INDEX gone_writers_by_laid_at ON writer_tombstones (laid_at);

CREATE TABLE reading_copies_heard (
    reading_copy TEXT PRIMARY KEY,
    project TEXT NOT NULL,
    open_until BIGINT,
    version BIGINT NOT NULL,
    drafts_dropped BOOLEAN NOT NULL DEFAULT FALSE
);

-- The copies closing, whose drafts are still to be dropped once they are closed.
CREATE INDEX reading_copies_closing ON reading_copies_heard (open_until)
    WHERE open_until IS NOT NULL AND NOT drafts_dropped;

CREATE TABLE reading_copy_tombstones (
    reading_copy TEXT PRIMARY KEY,
    laid_at BIGINT NOT NULL
);

CREATE INDEX gone_reading_copies_by_laid_at ON reading_copy_tombstones (laid_at);

CREATE TABLE guest_names (
    guest TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version BIGINT NOT NULL
);

CREATE TABLE guest_name_tombstones (
    guest TEXT PRIMARY KEY,
    laid_at BIGINT NOT NULL
);

CREATE INDEX forgotten_guest_names_by_laid_at ON guest_name_tombstones (laid_at);

CREATE TABLE known_project_guests (
    known TEXT PRIMARY KEY,
    mentions_by_mail BOOLEAN NOT NULL,
    known_since BIGINT NOT NULL,
    version BIGINT NOT NULL
);

CREATE TABLE known_project_guest_guests (
    guest TEXT PRIMARY KEY,
    known TEXT NOT NULL,
    -- Since when, and at which version of whom the project knows them, the guest was last told joined or let go of.
    known_since BIGINT NOT NULL,
    version BIGINT NOT NULL,
    let_go BOOLEAN NOT NULL
);

CREATE INDEX known_project_guest_guests_by_known ON known_project_guest_guests (known);

CREATE TABLE known_project_guest_tombstones (
    known TEXT PRIMARY KEY,
    laid_at BIGINT NOT NULL
);

CREATE INDEX forgotten_known_project_guests_by_laid_at ON known_project_guest_tombstones (laid_at);

CREATE TABLE watches (
    account TEXT NOT NULL,
    subject_kind TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    PRIMARY KEY (account, subject_kind, subject_id)
);

CREATE INDEX watches_by_subject ON watches (subject_kind, subject_id);

-- Drafts begun on a reading copy not heard of yet, found by their copy once it is heard of, and by their age once it never is.
CREATE TABLE pending_drafts (
    draft TEXT COLLATE "C" PRIMARY KEY,
    reading_copy TEXT COLLATE "C" NOT NULL,
    about TEXT NOT NULL,
    kind TEXT NOT NULL,
    comment TEXT NOT NULL,
    written_by_kind TEXT NOT NULL,
    written_by_id TEXT COLLATE "C" NOT NULL,
    written_at BIGINT NOT NULL
);

CREATE INDEX pending_drafts_by_copy ON pending_drafts (reading_copy, written_at, draft);
CREATE INDEX pending_drafts_by_age ON pending_drafts (written_at, draft);
