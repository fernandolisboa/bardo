-- 3D scenes (#735, docs/spec/3d-scenes.md, ADR-0067).

-- What a scene keeps as a 3D scene, as JSON: its map or its 3D model, the
-- ground, what Blender drew and the clip with its names. NULL for a scene
-- that never was one. Text of a newer Bardo is kept as it is.
ALTER TABLE scene ADD COLUMN three_d TEXT;

-- Whether the scene planner may propose relief maps: off for every channel
-- and video.
ALTER TABLE channel ADD COLUMN propose_maps INTEGER NOT NULL DEFAULT 0
    CHECK (propose_maps IN (0, 1));
ALTER TABLE video_settings ADD COLUMN propose_maps INTEGER NOT NULL DEFAULT 0
    CHECK (propose_maps IN (0, 1));
