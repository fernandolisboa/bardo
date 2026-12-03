-- A video's dossier (#435, docs/spec/dossier.md, ADR-0055): the marks the
-- video uses and the entries of what is known about its topic, each with
-- the pages it came from. One per video project, optional; deleted with
-- its video, and carried by backups, project packages and versions in
-- other languages.
--
-- `marks` holds the codes of the marks the video uses (fact, myth,
-- fiction), joined by commas; at least one.
CREATE TABLE dossier (
    video_project_id TEXT PRIMARY KEY NOT NULL
        REFERENCES video_project (id) ON DELETE CASCADE,
    marks            TEXT NOT NULL CHECK (marks <> ''),
    -- Unix time in milliseconds.
    created_at       INTEGER NOT NULL
) STRICT;

-- One line of a dossier. `position` keeps the order entries were added in.
-- `arrived` is the text it arrived with, which a later research matches on
-- so an entry the user edited is not brought back.
CREATE TABLE dossier_entry (
    id               TEXT PRIMARY KEY NOT NULL,
    video_project_id TEXT NOT NULL
        REFERENCES dossier (video_project_id) ON DELETE CASCADE,
    position         INTEGER NOT NULL,
    mark             TEXT NOT NULL CHECK (mark IN ('fact', 'myth', 'fiction')),
    kind             TEXT NOT NULL
        CHECK (kind IN ('event', 'person', 'place', 'work', 'thing', 'point')),
    name             TEXT,
    when_text        TEXT,
    text             TEXT NOT NULL,
    arrived          TEXT NOT NULL,
    origin           TEXT NOT NULL CHECK (origin IN ('typed', 'model')),
    state            TEXT NOT NULL CHECK (state IN ('confirmed', 'suggested', 'rejected')),
    -- Unix time in milliseconds.
    added_at         INTEGER NOT NULL,
    changed_at       INTEGER NOT NULL
) STRICT;

CREATE INDEX dossier_entry_dossier ON dossier_entry (video_project_id, position);

-- The pages an entry came from: those a research read (with a title and
-- when it was read), then the address the user pasted (neither).
CREATE TABLE dossier_entry_source (
    entry_id TEXT NOT NULL REFERENCES dossier_entry (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    address  TEXT NOT NULL,
    title    TEXT NOT NULL DEFAULT '',
    -- Unix time in milliseconds; NULL for an address the user pasted.
    read_at  INTEGER,
    PRIMARY KEY (entry_id, position)
) STRICT;
