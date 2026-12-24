-- Pose sheets (#823, docs/spec/posed-characters.md, ADR-0072): a World
-- character's poses and their mouths, one sheet per look. Every table names
-- the character, so linked copies follow the original's rows, and what a
-- sheet holds is named by numbers rather than ids, which a copy's rows
-- would not share.
CREATE TABLE pose_sheet (
    id            TEXT PRIMARY KEY NOT NULL,
    character_id  TEXT NOT NULL REFERENCES character (id) ON DELETE CASCADE,
    -- Its number among the character's sheets.
    number        INTEGER NOT NULL CHECK (number > 0),
    -- As a reference picture's look.
    look          TEXT NOT NULL,
    look_channel  TEXT,
    look_notes    TEXT,
    -- How many poses of the user's own it ever had: a key names one pose
    -- for good.
    own_ever      INTEGER NOT NULL DEFAULT 0 CHECK (own_ever >= 0),
    created_at    INTEGER NOT NULL,
    -- The original's row, for a linked copy's.
    copied_from   TEXT,
    UNIQUE (character_id, number)
) STRICT;

CREATE UNIQUE INDEX pose_sheet_look
    ON pose_sheet (character_id, look, IFNULL(look_channel, ''), IFNULL(look_notes, ''));

-- A pose the user described: `own-<number>` in a composition.
CREATE TABLE pose_sheet_own (
    character_id  TEXT NOT NULL,
    sheet         INTEGER NOT NULL,
    number        INTEGER NOT NULL CHECK (number > 0),
    name          TEXT NOT NULL,
    gesture       TEXT NOT NULL,
    PRIMARY KEY (character_id, sheet, number),
    FOREIGN KEY (character_id, sheet)
        REFERENCES pose_sheet (character_id, number) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

-- One picture of a sheet: a pose, or one of its mouths. The file is in the
-- owner's World folder.
CREATE TABLE pose_sheet_picture (
    id            TEXT PRIMARY KEY NOT NULL,
    character_id  TEXT NOT NULL,
    sheet         INTEGER NOT NULL,
    -- Its number in the sheet.
    number        INTEGER NOT NULL CHECK (number > 0),
    -- The pose's key, and the mouth's shape; NULL for the pose itself.
    pose          TEXT NOT NULL,
    mouth         TEXT,
    -- 'waiting' for the user's review; 'refused' by the provider; 'lost'
    -- when its answer was, which may have been drawn and charged.
    state         TEXT NOT NULL CHECK (state IN ('kept', 'waiting', 'refused', 'lost')),
    -- When it was drawn, refused or lost, in Unix milliseconds.
    at            INTEGER NOT NULL,
    -- No foreign key: jobs may be cleaned up.
    job_id        TEXT,
    -- What the provider said, for one that was not drawn.
    detail        TEXT,
    -- What follows is of a drawn one.
    file          TEXT,
    provider      TEXT,
    model         TEXT,
    prompt        TEXT,
    -- The number of the picture it was drawn from; NULL for a first pose.
    drawn_from    INTEGER,
    -- Where the figure stands, in pixels.
    width         INTEGER,
    height        INTEGER,
    head_top      INTEGER,
    head_middle   INTEGER,
    head_width    INTEGER,
    bottom        INTEGER,
    -- A mouth's patch; NULL when nothing changed.
    patch_x       INTEGER,
    patch_y       INTEGER,
    patch_width   INTEGER,
    patch_height  INTEGER,
    -- For a mouth: whether what changed is not one patch at the head.
    doubtful      INTEGER CHECK (doubtful IN (0, 1)),
    copied_from   TEXT,
    UNIQUE (character_id, sheet, number),
    FOREIGN KEY (character_id, sheet)
        REFERENCES pose_sheet (character_id, number) ON DELETE CASCADE,
    CHECK ((state IN ('kept', 'waiting')) = (file IS NOT NULL))
) STRICT;

-- One kept, one waiting and one not drawn per place of a sheet.
CREATE UNIQUE INDEX pose_sheet_picture_place
    ON pose_sheet_picture (character_id, sheet, pose, IFNULL(mouth, ''),
        CASE state WHEN 'refused' THEN 'missing' WHEN 'lost' THEN 'missing' ELSE state END);
