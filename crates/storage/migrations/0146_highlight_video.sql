-- Highlights as videos of their own (#709, ADR-0065): what a video made
-- from a highlight holds of it and of its source. All of it is a copy, so
-- the video lives on when either goes; the two links only say where it came
-- from, and let a corrected credit reach it.
CREATE TABLE highlight_video (
    project_id     TEXT PRIMARY KEY NOT NULL
                   REFERENCES video_project (id) ON DELETE CASCADE,
    profile_id     TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    highlight_id   TEXT REFERENCES highlight (id) ON DELETE SET NULL,
    source_id      TEXT REFERENCES source_video (id) ON DELETE SET NULL,
    -- What the source's file is called, with no folder.
    source_file    TEXT NOT NULL,
    -- The stretch, from the start of the source's file.
    start_ms       INTEGER NOT NULL,
    end_ms         INTEGER NOT NULL,
    -- The line that opens it on screen; empty for none.
    opening        TEXT NOT NULL,
    -- Whom it credits; empty where nothing is said.
    author         TEXT NOT NULL,
    title          TEXT NOT NULL,
    address        TEXT NOT NULL,
    -- 1 once the user gave the video a credit of its own.
    own_credit     INTEGER NOT NULL CHECK (own_credit IN (0, 1)),
    -- Where the credit shows: the post's text, the picture ('off', 'start'
    -- or 'throughout') and a card at the end.
    credit_in_text INTEGER NOT NULL CHECK (credit_in_text IN (0, 1)),
    credit_screen  TEXT NOT NULL,
    credit_card    INTEGER NOT NULL CHECK (credit_card IN (0, 1)),
    CHECK (start_ms < end_ms)
) STRICT;

-- A highlight becomes one video.
CREATE UNIQUE INDEX highlight_video_highlight ON highlight_video (highlight_id)
    WHERE highlight_id IS NOT NULL;
CREATE INDEX highlight_video_source ON highlight_video (source_id) WHERE source_id IS NOT NULL;

-- A corrected credit reaches the videos that follow their source's,
-- whichever way the source was saved.
CREATE TRIGGER source_video_credit_reaches_videos
AFTER UPDATE OF author, title, address ON source_video
WHEN NEW.fingerprint = OLD.fingerprint
 AND (NEW.author IS NOT OLD.author OR NEW.title IS NOT OLD.title
      OR NEW.address IS NOT OLD.address)
BEGIN
    UPDATE highlight_video
    SET author = COALESCE(NEW.author, ''),
        title = COALESCE(NEW.title, ''),
        address = COALESCE(NEW.address, '')
    WHERE source_id = NEW.id AND own_credit = 0;
END;

-- With another file in its place, the source is of another video.
CREATE TRIGGER source_video_replaced_videos AFTER UPDATE OF fingerprint ON source_video
WHEN NEW.fingerprint <> OLD.fingerprint
BEGIN
    UPDATE highlight_video SET source_id = NULL, highlight_id = NULL WHERE source_id = NEW.id;
END;
