-- Following who speaks (#710): where the faces of a highlight's piece are,
-- the user's picks per shot, and two more ways a picture fills a 9:16 frame.

-- What was found in a piece, looked at once. It is of that piece alone: a
-- piece cut anew starts without it.
CREATE TABLE piece_faces (
    piece_id TEXT PRIMARY KEY NOT NULL
             REFERENCES highlight_piece (id) ON DELETE CASCADE,
    -- The size of the piece's picture.
    width    INTEGER NOT NULL CHECK (width > 0),
    height   INTEGER NOT NULL CHECK (height > 0),
    -- 0 where only the shots are known: the models that find faces were not
    -- on the computer.
    looked   INTEGER NOT NULL CHECK (looked IN (0, 1)),
    -- JSON, one entry a shot, in the piece's own time and with places in
    -- ten-thousandths of the picture:
    -- [[start_ns, end_ns, number of the face that speaks or null,
    --   [[[at_ms, x, y, width, height], …] for each face]], …].
    shots    TEXT NOT NULL
) STRICT;

-- The user's picks for shots of the piece, by when each starts in it, JSON:
-- [[start_ns, "face", [number]], [start_ns, "at", [x, y]], …].
ALTER TABLE timeline ADD COLUMN shot_windows TEXT NOT NULL DEFAULT '[]';

-- 'blur' and 'follow' beside the framings there were. SQLite cannot change
-- a CHECK in place, so the table is rebuilt, each column as it was.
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
    framing           TEXT NOT NULL DEFAULT 'crop'
                      CHECK (framing IN ('crop', 'fit', 'blur', 'follow')),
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
     motion_strength, kept_as_is, piece)
SELECT project_id, track, position, scene, file, start_ns, at_ns, duration_ns, fade_in_ns,
    fade_out_ns, framing, crop_x, crop_y, transition, transition_frames, motion,
    motion_strength, kept_as_is, piece
FROM timeline_item;

DROP TABLE timeline_item;

ALTER TABLE timeline_item_new RENAME TO timeline_item;

-- A stretch of a piece starts out following from now on, and those whose
-- window the user never moved start doing so.
UPDATE timeline_item SET framing = 'follow'
WHERE piece = 1 AND framing = 'crop' AND crop_x = 500 AND crop_y = 500;
