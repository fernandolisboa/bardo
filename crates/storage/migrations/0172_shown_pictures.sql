-- The World's pictures that composed scenes show (#825,
-- docs/spec/posed-characters.md § When pictures change): a character's
-- poses and mouths, and the places behind it. A row is made the first time
-- something shows the picture and says all that drawing it takes, so it
-- outlives the picture in the World: one that was replaced or removed there
-- keeps its file while anything below is linked to it.
CREATE TABLE shown_picture (
    id                TEXT PRIMARY KEY NOT NULL,
    profile_id        TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    -- Whose World folder holds the file; NULL for the global library's.
    owner_project_id  TEXT REFERENCES project (id) ON DELETE CASCADE,
    -- The character or the place it is of, while it exists.
    character_id      TEXT REFERENCES character (id) ON DELETE SET NULL,
    -- The picture's id in the World. No foreign key: it may be gone.
    picture_id        TEXT NOT NULL,
    file              TEXT NOT NULL,
    -- NULL for a place's picture.
    sheet_id          TEXT,
    pose              TEXT,
    -- NULL for the pose itself.
    mouth             TEXT,
    -- A pose: where the sheet's first pose stands in this picture's pixels,
    -- and whether the sheet reads as a photograph.
    head_top          INTEGER,
    head_middle       INTEGER,
    bottom            INTEGER,
    photographic      INTEGER CHECK (photographic IN (0, 1)),
    -- A mouth: the pose's picture it is a patch of, and the patch.
    of_picture_id     TEXT,
    patch_x           INTEGER,
    patch_y           INTEGER,
    patch_width       INTEGER,
    patch_height      INTEGER,
    -- Unix milliseconds.
    made_at           INTEGER NOT NULL,
    CHECK ((sheet_id IS NULL) = (pose IS NULL)),
    CHECK ((head_top IS NOT NULL) = (pose IS NOT NULL AND mouth IS NULL)),
    CHECK ((of_picture_id IS NOT NULL) = (mouth IS NOT NULL)),
    CHECK ((patch_x IS NOT NULL) = (mouth IS NOT NULL))
) STRICT;

CREATE INDEX shown_picture_sheet ON shown_picture (sheet_id);
CREATE INDEX shown_picture_picture ON shown_picture (picture_id);
CREATE INDEX shown_picture_character ON shown_picture (character_id);
CREATE INDEX shown_picture_file ON shown_picture (owner_project_id, file);

-- Who shows it. `speaking`: a pose whose mouth may move, whatever mouths it
-- had then. A shown picture never goes while one of these names it.
CREATE TABLE scene_shows (
    plan_id   TEXT NOT NULL,
    position  INTEGER NOT NULL,
    shown_id  TEXT NOT NULL REFERENCES shown_picture (id),
    speaking  INTEGER NOT NULL CHECK (speaking IN (0, 1)),
    PRIMARY KEY (plan_id, position, shown_id),
    FOREIGN KEY (plan_id, position) REFERENCES scene (plan_id, position) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

CREATE INDEX scene_shows_shown ON scene_shows (shown_id);

-- What a rendered file was drawn with.
CREATE TABLE render_shows (
    render_id  TEXT NOT NULL REFERENCES render (id) ON DELETE CASCADE,
    shown_id   TEXT NOT NULL REFERENCES shown_picture (id),
    speaking   INTEGER NOT NULL CHECK (speaking IN (0, 1)),
    PRIMARY KEY (render_id, shown_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX render_shows_shown ON render_shows (shown_id);

-- What a video keeps since it went out, beside its pinned graphics.
CREATE TABLE video_holds (
    project_id  TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    shown_id    TEXT NOT NULL REFERENCES shown_picture (id),
    speaking    INTEGER NOT NULL CHECK (speaking IN (0, 1)),
    PRIMARY KEY (project_id, shown_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX video_holds_shown ON video_holds (shown_id);
