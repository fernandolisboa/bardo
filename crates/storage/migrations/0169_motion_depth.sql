-- Depth on moving stills (#480): whether what is near moves a little more
-- than what is far. Off in every cut and channel from before: a rough cut
-- nobody edited is rebuilt from its channel, so depth there would change
-- cuts and outdate renders made before. New channels get it from the
-- domain's default.
ALTER TABLE timeline_item ADD COLUMN motion_depth INTEGER NOT NULL DEFAULT 0;
ALTER TABLE localized_scene ADD COLUMN motion_depth INTEGER NOT NULL DEFAULT 0;
ALTER TABLE channel ADD COLUMN motion_depth INTEGER NOT NULL DEFAULT 0;
ALTER TABLE video_settings ADD COLUMN motion_depth INTEGER NOT NULL DEFAULT 0;
ALTER TABLE video_project ADD COLUMN own_motion_depth INTEGER NOT NULL DEFAULT 0;
