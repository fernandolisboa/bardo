-- The models per video (#607, ADR-0061 as amended). A channel gains a text
-- model beside its picture and clip models, and a loose video's own
-- settings hold the same; a video holds the models and the motion guide
-- renderer the user picked for it. Provider and model are set together or
-- not at all, and NULL follows: the video its channel, the channel
-- Settings. Empty everywhere until the user picks, so every video is made
-- as before. Codes are checked by the domain, as the channel's are.
ALTER TABLE channel ADD COLUMN text_provider TEXT;
ALTER TABLE channel ADD COLUMN text_model TEXT;
ALTER TABLE video_settings ADD COLUMN text_provider TEXT;
ALTER TABLE video_settings ADD COLUMN text_model TEXT;
ALTER TABLE video_project ADD COLUMN own_text_provider TEXT;
ALTER TABLE video_project ADD COLUMN own_text_model TEXT;
ALTER TABLE video_project ADD COLUMN own_picture_provider TEXT;
ALTER TABLE video_project ADD COLUMN own_picture_model TEXT;
ALTER TABLE video_project ADD COLUMN own_clip_provider TEXT;
ALTER TABLE video_project ADD COLUMN own_clip_model TEXT;
ALTER TABLE video_project ADD COLUMN own_guide_renderer TEXT;
-- Whether a video may have models of its own: on until the user turns it
-- off, and then every video is made with its channel's.
ALTER TABLE user_profile ADD COLUMN models_per_video INTEGER NOT NULL DEFAULT 1
    CHECK (models_per_video IN (0, 1));
