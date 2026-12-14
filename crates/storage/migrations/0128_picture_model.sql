-- The picture model (#573, ADR-0061 §8): the user's default, a channel's
-- own and a video's own settings' (as clip models are kept: provider and
-- model, both or neither). Empty everywhere until the user picks one, so
-- every picture is drawn as before, with the catalog's default.
ALTER TABLE user_profile ADD COLUMN picture_provider TEXT;
ALTER TABLE user_profile ADD COLUMN picture_model TEXT;
ALTER TABLE channel ADD COLUMN picture_provider TEXT;
ALTER TABLE channel ADD COLUMN picture_model TEXT;
ALTER TABLE video_settings ADD COLUMN picture_provider TEXT;
ALTER TABLE video_settings ADD COLUMN picture_model TEXT;
