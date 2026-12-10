-- Found scenes in the scene plan (#444, docs/spec/dossier.md *Found
-- scenes in the plan*, ADR-0056 point 9).
--
-- The media asset a found scene shows: a found asset or a declared
-- import of the scene's project. No reference: a scene whose asset is
-- gone (or belongs to another project) reads as a drawn scene, and the
-- asset's file, kind and length are read with the scene. Kept while the
-- scene is drawn, so turning it back costs nothing.
ALTER TABLE scene ADD COLUMN found_asset_id TEXT;
-- Where the footage plays from, in its own time.
ALTER TABLE scene ADD COLUMN found_in_point_ns INTEGER NOT NULL DEFAULT 0
    CHECK (found_in_point_ns >= 0);
-- The channel's stretch limit, in percent, when the footage was placed
-- under its *stretch* fit; NULL under *cover*, where the last frame holds.
ALTER TABLE scene ADD COLUMN found_stretch_percent INTEGER
    CHECK (found_stretch_percent IS NULL OR found_stretch_percent BETWEEN 1 AND 100);
-- Whether a drawn scene next to a found one is drawn with its look line.
ALTER TABLE scene ADD COLUMN matches_neighbour INTEGER NOT NULL DEFAULT 1
    CHECK (matches_neighbour IN (0, 1));
-- Whether the scene shows a real event or a real person.
ALTER TABLE scene ADD COLUMN reconstruction INTEGER NOT NULL DEFAULT 0
    CHECK (reconstruction IN (0, 1));

-- The reuse share above which a video shows the reuse notice (Settings ›
-- Dossier), in percent.
ALTER TABLE user_profile ADD COLUMN reuse_threshold INTEGER NOT NULL DEFAULT 40
    CHECK (reuse_threshold BETWEEN 1 AND 100);
