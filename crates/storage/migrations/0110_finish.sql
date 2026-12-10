-- The finish (#445, docs/spec/dossier.md *The finish*): how every picture
-- of a cut is graded, the clips a cut keeps as they are, and the finish a
-- channel's new cuts (and a video's own settings) start in. Codes are
-- checked by the domain, as the caption styles are.

-- Cuts, channels and versions from before keep their pictures as they
-- were: *none* grades nothing, and no clip is kept apart.
ALTER TABLE timeline ADD COLUMN finish TEXT NOT NULL DEFAULT 'none';
ALTER TABLE timeline_item ADD COLUMN kept_as_is INTEGER NOT NULL DEFAULT 0
    CHECK (kept_as_is IN (0, 1));
ALTER TABLE channel ADD COLUMN finish TEXT NOT NULL DEFAULT 'none';
ALTER TABLE video_settings ADD COLUMN finish TEXT NOT NULL DEFAULT 'none';
ALTER TABLE localization ADD COLUMN finish TEXT NOT NULL DEFAULT 'none';
ALTER TABLE localized_scene ADD COLUMN kept_as_is INTEGER NOT NULL DEFAULT 0
    CHECK (kept_as_is IN (0, 1));
