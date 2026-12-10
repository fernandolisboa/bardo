-- Follow-on clips (#446, docs/spec/dossier.md *Follow-on clips*,
-- ADR-0056 point 8).
--
-- *Start from the previous scene*: the scene's next clip starts from the
-- last frame of the scene before instead of its own image. Off unless the
-- user turns it on.
ALTER TABLE scene ADD COLUMN follows_on INTEGER NOT NULL DEFAULT 0
    CHECK (follows_on IN (0, 1));
-- *and end on this scene's image*, with a model that ends on a frame.
ALTER TABLE scene ADD COLUMN ends_on_image INTEGER NOT NULL DEFAULT 0
    CHECK (ends_on_image IN (0, 1));
-- Whether the planner said the scene continues the one before: Bardo's
-- suggestion, never turned on by itself.
ALTER TABLE scene ADD COLUMN continues INTEGER NOT NULL DEFAULT 0
    CHECK (continues IN (0, 1));

-- The frame a follow-on clip started from: a file of the project folder,
-- and where in it for a video (NULL for a still). NULL file for any other
-- clip.
ALTER TABLE scene_clip ADD COLUMN follows_file TEXT;
ALTER TABLE scene_clip ADD COLUMN follows_at_ns INTEGER
    CHECK (follows_at_ns IS NULL OR (follows_file IS NOT NULL AND follows_at_ns >= 0));
