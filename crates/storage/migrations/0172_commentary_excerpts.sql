-- Excerpts for commentary or criticism (#479, docs/spec/dossier.md
-- *Excerpts for commentary*, ADR-0068).
--
-- A declared import can be used on the basis of commentary or criticism,
-- its detail being the work. SQLite cannot change a CHECK in place, so the
-- table is rebuilt (as in 0055).
CREATE TABLE declared_import_new (
    asset_id    TEXT PRIMARY KEY NOT NULL REFERENCES media_asset (id) ON DELETE CASCADE,
    project_id  TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    basis       TEXT NOT NULL
        CHECK (basis IN ('publisher-rules', 'press-kit', 'permission', 'my-own', 'other',
                         'commentary')),
    detail      TEXT NOT NULL,
    credit_line TEXT NOT NULL,
    notice      TEXT NOT NULL,
    -- Unix time in milliseconds.
    declared_at INTEGER NOT NULL
) STRICT;

INSERT INTO declared_import_new
    (asset_id, project_id, basis, detail, credit_line, notice, declared_at)
SELECT asset_id, project_id, basis, detail, credit_line, notice, declared_at
FROM declared_import ORDER BY rowid;

DROP TABLE declared_import;

ALTER TABLE declared_import_new RENAME TO declared_import;

CREATE INDEX declared_import_project ON declared_import (project_id);

-- An excerpt belongs to the video and outlives any one cut.
CREATE TABLE commentary_excerpt (
    id           TEXT PRIMARY KEY NOT NULL,
    project_id   TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    asset_id     TEXT NOT NULL REFERENCES media_asset (id) ON DELETE CASCADE,
    -- What it plays of the file, in order: a JSON list of [start, end] in
    -- nanoseconds. Saving a cut that plays it writes this too.
    stretches    TEXT NOT NULL,
    -- What it is for: a kind, the user's words, both or neither.
    purpose      TEXT CHECK (purpose IN ('criticised', 'illustration', 'historical', 'another')),
    purpose_words TEXT NOT NULL,
    -- The sentences that comment on it: a JSON list of their words and their
    -- places among the narration's.
    ties         TEXT NOT NULL,
    -- How it was last placed.
    placing      TEXT NOT NULL CHECK (placing IN ('over-voice', 'in-pause')),
    -- Unix time in milliseconds.
    created_at   INTEGER NOT NULL
) STRICT;

CREATE INDEX commentary_excerpt_project ON commentary_excerpt (project_id);
CREATE INDEX commentary_excerpt_asset ON commentary_excerpt (asset_id);

-- The excerpt a clip of the cut plays. A cut left behind by a new narration
-- does not keep one from being removed.
ALTER TABLE timeline_item
    ADD COLUMN excerpt_id TEXT REFERENCES commentary_excerpt (id) ON DELETE SET NULL;

-- The excerpts a rendered file shows, with all that their measures and
-- their record need (JSON); NULL for a file that shows none.
ALTER TABLE rendered_cut ADD COLUMN excerpts TEXT;

-- The limits their measures are compared with, NULL for no limit: how many
-- seconds one plays, how much of a file is shown and how much commentary
-- there is for them, in percent. Bardo's rules of thumb until the user
-- changes them.
ALTER TABLE user_profile ADD COLUMN excerpt_length INTEGER DEFAULT 15;
ALTER TABLE user_profile ADD COLUMN excerpt_share INTEGER DEFAULT 10;
ALTER TABLE user_profile ADD COLUMN excerpt_commentary INTEGER DEFAULT 100;
