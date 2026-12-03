-- The dossier check (#438, docs/spec/dossier.md, ADR-0055 point 10): what
-- a video's script states about the world, each statement tied to the
-- confirmed entry of its dossier that backs it and to how the sentence
-- frames it, or left unbacked. A video keeps one check for its current
-- script and one for a regenerated script waiting for review, as the
-- claims check of an ad does (0071).
CREATE TABLE dossier_check (
    video_project_id TEXT NOT NULL
        REFERENCES dossier (video_project_id) ON DELETE CASCADE,
    -- 'current' or 'pending': which of the video's scripts it read.
    script           TEXT NOT NULL CHECK (script IN ('current', 'pending')),
    -- The script as the check read it: a check of another text is out of
    -- date.
    text             TEXT NOT NULL,
    -- The confirmed entries as the check read them, numbered: once they
    -- read otherwise the check is out of date.
    entries          TEXT NOT NULL,
    -- Unix time in milliseconds.
    checked_at       INTEGER NOT NULL,
    model            TEXT NOT NULL,
    -- The job that checked it, so a resumed job does not check twice.
    job_id           TEXT,
    PRIMARY KEY (video_project_id, script)
) STRICT, WITHOUT ROWID;

CREATE TABLE dossier_check_statement (
    video_project_id TEXT NOT NULL,
    script           TEXT NOT NULL,
    position         INTEGER NOT NULL CHECK (position >= 0),
    -- The sentence of the checked script that states it, from 0; NULL
    -- when the checker named a sentence the script does not have.
    sentence         INTEGER CHECK (sentence >= 0),
    says             TEXT NOT NULL,
    -- 'true', 'claim' or 'story': how the sentence frames it.
    framed           TEXT NOT NULL,
    -- The confirmed entry that backs it and that entry's mark as the
    -- check read it; both NULL when no entry does. No foreign key: a
    -- dossier's entries are written again whole, and a check that read
    -- an entry since gone is out of date and says so.
    entry_id         TEXT,
    entry_mark       TEXT,
    CHECK ((entry_id IS NULL) = (entry_mark IS NULL)),
    PRIMARY KEY (video_project_id, script, position),
    FOREIGN KEY (video_project_id, script)
        REFERENCES dossier_check (video_project_id, script)
        ON DELETE CASCADE ON UPDATE CASCADE
) STRICT, WITHOUT ROWID;
