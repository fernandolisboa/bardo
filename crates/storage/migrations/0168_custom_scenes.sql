-- Custom scenes (#741, docs/spec/custom-scenes.md, ADR-0066).

-- What a scene keeps as a custom scene, as JSON: what it shows, its page in
-- use, one that waits for review, an attempt, and the writing under way.
-- NULL for a scene that never was one. Text of a newer Bardo is kept as it
-- is.
ALTER TABLE scene ADD COLUMN custom TEXT;

-- Whether the scene planner may propose them: off for every channel and
-- video, since each one is paid.
ALTER TABLE channel ADD COLUMN propose_custom INTEGER NOT NULL DEFAULT 0
    CHECK (propose_custom IN (0, 1));
ALTER TABLE video_settings ADD COLUMN propose_custom INTEGER NOT NULL DEFAULT 0
    CHECK (propose_custom IN (0, 1));

-- Who writes and corrects scene code: a provider and its main model
-- ('openai:gpt-6.3-astra'), or NULL for the same as text.
ALTER TABLE user_profile ADD COLUMN scene_writing TEXT;
