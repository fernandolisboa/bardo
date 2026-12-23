-- Running a video ahead (#506, ADR-0058, docs/spec/run-ahead.md).

CREATE TABLE run_ahead (
    id               TEXT PRIMARY KEY NOT NULL,
    project_id       TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    profile_id       TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    -- Where the video was when it started: a run ahead does not follow it to
    -- another channel or project.
    channel_id       TEXT,
    owner_project_id TEXT,
    -- What the user chose in the form, JSON.
    choices          TEXT NOT NULL,
    -- When the user accepted its risks, and which statement of them.
    accepted_at      INTEGER NOT NULL,
    statement        INTEGER NOT NULL,
    -- 'going', 'halted' (with the reason, JSON) or 'reached'.
    state            TEXT NOT NULL,
    halt             TEXT,
    -- Milliseconds since 1970.
    started_at       INTEGER NOT NULL,
    continued_at     INTEGER,
    ended_at         INTEGER,
    -- 1 once the user closed its strip.
    closed           INTEGER NOT NULL DEFAULT 0 CHECK (closed IN (0, 1))
) STRICT;

CREATE INDEX run_ahead_of_project ON run_ahead (project_id, started_at);

-- A video has one going at a time.
CREATE UNIQUE INDEX run_ahead_going ON run_ahead (project_id) WHERE state = 'going';

-- The steps it took. Whether one ended well is its job's to say.
CREATE TABLE run_ahead_step (
    run_id   TEXT NOT NULL REFERENCES run_ahead (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    kind     TEXT NOT NULL,
    -- What it was taken for, where a step may be taken for other things.
    things   TEXT NOT NULL,
    -- Its job; NULL for a step that is done at once.
    job_id   TEXT,
    taken_at INTEGER NOT NULL,
    -- 1 once the user went on past how it ended.
    settled  INTEGER NOT NULL CHECK (settled IN (0, 1)),
    PRIMARY KEY (run_id, position)
) STRICT;

-- The run ahead a job was queued by.
ALTER TABLE job ADD COLUMN run_ahead_id TEXT REFERENCES run_ahead (id) ON DELETE SET NULL;

CREATE INDEX job_run_ahead ON job (run_ahead_id) WHERE run_ahead_id IS NOT NULL;

-- What a run ahead made or confirmed, until the user sees it. A row stays
-- once seen, so nothing marks it again.
CREATE TABLE unseen (
    project_id TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    -- 'dossier_entry' or 'script'.
    kind       TEXT NOT NULL,
    -- The entry, or the generation the script came from.
    thing_id   TEXT NOT NULL,
    -- NULL where the video came without the run ahead: a version, a package.
    run_id     TEXT REFERENCES run_ahead (id) ON DELETE SET NULL,
    made_at    INTEGER NOT NULL,
    seen_at    INTEGER,
    -- 'marked', 'edited' or 'replaced'.
    seen_how   TEXT,
    PRIMARY KEY (project_id, kind, thing_id),
    CHECK ((seen_at IS NULL) = (seen_how IS NULL))
) STRICT;

CREATE INDEX unseen_run ON unseen (run_id) WHERE run_id IS NOT NULL;

-- The choices the last run ahead of a channel's videos had, or of the loose
-- videos'. JSON, as in the settings file.
CREATE TABLE run_ahead_last_choices (
    profile_id TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    channel_id TEXT REFERENCES channel (id) ON DELETE CASCADE,
    choices    TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX run_ahead_last_choices_of
    ON run_ahead_last_choices (profile_id, COALESCE(channel_id, ''));
