-- The first three scenes have no clip, and the video has no cap.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
UPDATE scene_clip SET slot = 'current';
DELETE FROM scene_clip WHERE position < 3;
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
