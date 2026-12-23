-- The cut of a highlight (#708, ADR-0065): the piece of a source video it
-- plays, kept in the video's folder with its sound and its words, and
-- saved cuts made on such a piece instead of a scene plan and a narration.

-- One piece to a video. It names no source: it stays when the source goes.
CREATE TABLE highlight_piece (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL UNIQUE REFERENCES video_project (id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    -- Files of the video's folder. The voice may be replaced by another
    -- with the same timing.
    picture    TEXT NOT NULL,
    voice      TEXT NOT NULL,
    -- Where the piece starts in the source, as measured.
    from_ns    INTEGER NOT NULL CHECK (from_ns >= 0),
    length_ns  INTEGER NOT NULL CHECK (length_ns > 0),
    -- The highlight, in the piece's own time.
    start_ns   INTEGER NOT NULL CHECK (start_ns >= 0),
    end_ns     INTEGER NOT NULL,
    -- JSON, in the piece's own time:
    -- [[text, start_ns, end_ns, speaker number or null], …].
    words      TEXT NOT NULL,
    -- Unix time in milliseconds.
    made_at    INTEGER NOT NULL,
    CHECK (start_ns < end_ns)
) STRICT;

-- The cut again, made on a plan with its narration or on a piece. SQLite
-- cannot drop a NOT NULL or change a CHECK in place, so both tables are
-- rebuilt, each column as it was.
CREATE TABLE timeline_new (
    project_id        TEXT PRIMARY KEY NOT NULL
                      REFERENCES video_project (id) ON DELETE CASCADE,
    profile_id        TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    -- What it was made on. No foreign keys: another one in its place
    -- leaves the cut behind.
    scene_plan_id     TEXT,
    narration_id      TEXT,
    piece_id          TEXT,
    -- Unix time in milliseconds.
    updated_at        INTEGER NOT NULL,
    duck_music        INTEGER NOT NULL DEFAULT 1 CHECK (duck_music IN (0, 1)),
    duck_depth_tenths INTEGER NOT NULL DEFAULT 120 CHECK (duck_depth_tenths > 0),
    has_captions      INTEGER NOT NULL DEFAULT 0 CHECK (has_captions IN (0, 1)),
    captions_shown    INTEGER NOT NULL DEFAULT 1 CHECK (captions_shown IN (0, 1)),
    caption_style     TEXT NOT NULL DEFAULT 'clean'
                      CHECK (caption_style IN ('clean', 'boxed', 'punch')),
    aspect            TEXT NOT NULL DEFAULT '16:9' CHECK (aspect IN ('16:9', '9:16')),
    caption_highlight TEXT NOT NULL DEFAULT 'off',
    finish            TEXT NOT NULL DEFAULT 'none',
    CHECK ((scene_plan_id IS NULL) = (narration_id IS NULL)),
    CHECK ((scene_plan_id IS NULL) <> (piece_id IS NULL))
) STRICT;

INSERT INTO timeline_new
    (project_id, profile_id, scene_plan_id, narration_id, updated_at, duck_music,
     duck_depth_tenths, has_captions, captions_shown, caption_style, aspect,
     caption_highlight, finish)
SELECT project_id, profile_id, scene_plan_id, narration_id, updated_at, duck_music,
    duck_depth_tenths, has_captions, captions_shown, caption_style, aspect,
    caption_highlight, finish
FROM timeline;

DROP TABLE timeline;

ALTER TABLE timeline_new RENAME TO timeline;

CREATE TABLE timeline_item_new (
    project_id        TEXT NOT NULL REFERENCES timeline (project_id) ON DELETE CASCADE,
    -- 'video', 'narration', 'music' or 'sfx'. A highlight's cut keeps no
    -- narration: its voice follows from its picture.
    track             TEXT NOT NULL,
    position          INTEGER NOT NULL CHECK (position >= 0),
    scene             INTEGER CHECK (scene >= 0),
    file              TEXT,
    start_ns          INTEGER NOT NULL CHECK (start_ns >= 0),
    at_ns             INTEGER NOT NULL CHECK (at_ns >= 0),
    duration_ns       INTEGER NOT NULL CHECK (duration_ns > 0),
    fade_in_ns        INTEGER NOT NULL DEFAULT 0 CHECK (fade_in_ns >= 0),
    fade_out_ns       INTEGER NOT NULL DEFAULT 0 CHECK (fade_out_ns >= 0),
    framing           TEXT NOT NULL DEFAULT 'crop' CHECK (framing IN ('crop', 'fit')),
    crop_x            INTEGER NOT NULL DEFAULT 500 CHECK (crop_x BETWEEN 0 AND 1000),
    crop_y            INTEGER NOT NULL DEFAULT 500 CHECK (crop_y BETWEEN 0 AND 1000),
    transition        TEXT,
    transition_frames INTEGER CHECK (transition_frames > 0),
    motion            TEXT,
    motion_strength   TEXT,
    kept_as_is        INTEGER NOT NULL DEFAULT 0 CHECK (kept_as_is IN (0, 1)),
    -- 1 for a stretch of the piece the cut was made on.
    piece             INTEGER NOT NULL DEFAULT 0 CHECK (piece IN (0, 1)),
    -- A video item shows a scene, a file or the piece; an audio item plays
    -- a file.
    CHECK ((scene IS NOT NULL) + (file IS NOT NULL) + piece = 1),
    CHECK (track = 'video' OR file IS NOT NULL),
    PRIMARY KEY (project_id, track, position)
) STRICT, WITHOUT ROWID;

INSERT INTO timeline_item_new
    (project_id, track, position, scene, file, start_ns, at_ns, duration_ns, fade_in_ns,
     fade_out_ns, framing, crop_x, crop_y, transition, transition_frames, motion,
     motion_strength, kept_as_is)
SELECT project_id, track, position, scene, file, start_ns, at_ns, duration_ns, fade_in_ns,
    fade_out_ns, framing, crop_x, crop_y, transition, transition_frames, motion,
    motion_strength, kept_as_is
FROM timeline_item;

DROP TABLE timeline_item;

ALTER TABLE timeline_item_new RENAME TO timeline_item;
