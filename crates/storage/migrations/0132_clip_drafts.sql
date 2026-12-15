-- Drafts and finals for scene clips (#604): a channel can make its scene
-- clips as cheap drafts first (off keeps clips as before), and a clip that
-- is a draft keeps what its final needs: the provider's id of the draft's
-- work, the model whose draft it is, how its final is made (the model
-- finishes it or it is upscaled).
ALTER TABLE channel
    ADD COLUMN clip_drafts INTEGER NOT NULL DEFAULT 0;
ALTER TABLE scene_clip
    ADD COLUMN draft_handle TEXT;
ALTER TABLE scene_clip
    ADD COLUMN draft_model TEXT;
ALTER TABLE scene_clip
    ADD COLUMN draft_final TEXT;
-- A video's own settings carry it too.
ALTER TABLE video_settings
    ADD COLUMN clip_drafts INTEGER NOT NULL DEFAULT 0;
