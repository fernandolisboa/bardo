-- The model a video's Animated hook makes its clips with (#862), Kling's id
-- of it (HookModel). A video from before this migration keeps the one the
-- mode used then, and its price, until the user moves it; a new video is
-- always saved with its own.
ALTER TABLE video_project ADD COLUMN hook_model TEXT NOT NULL DEFAULT 'kling-2.6/720p'
    CHECK (hook_model IN ('kling-2.6/720p', 'kling-3.0/1080p'));
