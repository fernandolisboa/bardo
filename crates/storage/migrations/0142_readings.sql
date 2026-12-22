-- Readings (#706, ADR-0065): what is said in a long video, by whom and
-- when, what else is heard and where the shot changes. A reading belongs
-- to a file, by its fingerprint, and not to the source video that asked
-- for it: whatever else uses the same file finds it read.
CREATE TABLE reading (
    id          TEXT PRIMARY KEY NOT NULL,
    profile_id  TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    fingerprint TEXT NOT NULL,
    -- Unix time in milliseconds.
    created_at  INTEGER NOT NULL,
    UNIQUE (profile_id, fingerprint)
) STRICT;

-- A stretch heard in one request, kept as soon as it was answered: the
-- parts are the job's checkpoint.
CREATE TABLE reading_part (
    reading_id      TEXT NOT NULL REFERENCES reading (id) ON DELETE CASCADE,
    start_ms        INTEGER NOT NULL,
    end_ms          INTEGER NOT NULL,
    provider        TEXT NOT NULL,
    model           TEXT NOT NULL,
    -- Whether the provider tells who speaks, and what else is heard.
    tells_speakers  INTEGER NOT NULL,
    tells_sounds    INTEGER NOT NULL,
    -- JSON: [[text, start_ms, end_ms, speaker number or null], …].
    words           TEXT NOT NULL,
    -- JSON: [[text, start_ms, end_ms], …].
    sounds          TEXT NOT NULL,
    PRIMARY KEY (reading_id, start_ms),
    CHECK (start_ms < end_ms)
) STRICT;

-- A stretch whose shot changes were looked for.
CREATE TABLE reading_shots (
    reading_id TEXT NOT NULL REFERENCES reading (id) ON DELETE CASCADE,
    start_ms   INTEGER NOT NULL,
    end_ms     INTEGER NOT NULL,
    -- JSON: [ms, …].
    changes    TEXT NOT NULL,
    PRIMARY KEY (reading_id, start_ms),
    CHECK (start_ms < end_ms)
) STRICT;

-- Who speaks: told apart in each part on its own, named and joined by the
-- user.
CREATE TABLE reading_speaker (
    reading_id TEXT NOT NULL REFERENCES reading (id) ON DELETE CASCADE,
    number     INTEGER NOT NULL,
    name       TEXT,
    -- The speaker the user said this one is.
    same_as    INTEGER,
    PRIMARY KEY (reading_id, number)
) STRICT;

CREATE INDEX source_video_fingerprint ON source_video (profile_id, fingerprint);

-- A reading goes with the last source that uses its file, however it goes:
-- removed, with its project, or given another file.
CREATE TRIGGER source_video_removed_reading AFTER DELETE ON source_video
BEGIN
    DELETE FROM reading
    WHERE profile_id = OLD.profile_id AND fingerprint = OLD.fingerprint
      AND NOT EXISTS (SELECT 1 FROM source_video s
                      WHERE s.profile_id = OLD.profile_id AND s.fingerprint = OLD.fingerprint);
END;

CREATE TRIGGER source_video_replaced_reading AFTER UPDATE OF fingerprint ON source_video
WHEN NEW.fingerprint <> OLD.fingerprint
BEGIN
    DELETE FROM reading
    WHERE profile_id = OLD.profile_id AND fingerprint = OLD.fingerprint
      AND NOT EXISTS (SELECT 1 FROM source_video s
                      WHERE s.profile_id = OLD.profile_id AND s.fingerprint = OLD.fingerprint);
END;
