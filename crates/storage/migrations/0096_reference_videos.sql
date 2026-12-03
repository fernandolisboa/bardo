-- Reference videos (#384, docs/spec/learned-styles.md, ADR-0052): the
-- videos a learned style is learned from. Bardo keeps what was written
-- about one and numbers measured on it, never the video.
--
-- `file_name` and `length_ms` describe the file; `label` is the user's
-- (empty until typed) and reaches no prompt. The excerpt that is analysed
-- starts at `excerpt_start_ms` and runs for `excerpt_ms`. `confirmed_at`
-- is when the user confirmed the video is theirs or that they may use it
-- this way. `source` is where the file is read from, kept only until the
-- analysis lands and cleared in everything that leaves the computer.
--
-- `analysis` is the analysis as JSON (observations per section, the
-- video's subject, names, moments, the share with music), with the model
-- and time it was written; the measures are columns of their own, in
-- milliseconds and tenths of a LUFS. `failure` says why the last try
-- failed. Times are Unix time in milliseconds.
--
-- A linked copy of a style carries no reference videos; they go with the
-- style when it is deleted.
CREATE TABLE reference_video (
    id                TEXT PRIMARY KEY NOT NULL,
    style_id          TEXT NOT NULL REFERENCES learned_style (id) ON DELETE CASCADE,
    file_name         TEXT NOT NULL,
    length_ms         INTEGER NOT NULL,
    label             TEXT NOT NULL DEFAULT '',
    excerpt_start_ms  INTEGER NOT NULL DEFAULT 0,
    excerpt_ms        INTEGER NOT NULL,
    confirmed_at      INTEGER NOT NULL,
    source            TEXT,
    analysis          TEXT,
    analysed_at       INTEGER,
    analysis_model    TEXT,
    measured_ms       INTEGER,
    shots             INTEGER,
    average_shot_ms   INTEGER,
    median_shot_ms    INTEGER,
    loudness_tenths   INTEGER,
    failure           TEXT,
    added_at          INTEGER NOT NULL
) STRICT;

CREATE INDEX reference_video_style ON reference_video (style_id, added_at);

-- Files Bardo staged at a provider and has yet to see removed (ADR-0052,
-- decision 5): listed before the analysis is asked for, worked through
-- when Bardo starts and after every learning job. `owner_project_id` is
-- the project whose key staged the file; it names no row, so the entry
-- outlives the project.
CREATE TABLE provider_file (
    name             TEXT PRIMARY KEY NOT NULL,
    profile_id       TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    provider         TEXT NOT NULL,
    mime             TEXT NOT NULL,
    owner_project_id TEXT,
    staged_at        INTEGER NOT NULL
) STRICT;

-- The most minutes of one reference video Bardo analyses: a profile
-- setting, from 1 to 60.
ALTER TABLE user_profile
    ADD COLUMN analysis_limit INTEGER NOT NULL DEFAULT 10;
