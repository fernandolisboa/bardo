-- The first three scenes have no clip, and the third is composed.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
DELETE FROM scene_clip WHERE position < 3;
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE scene SET clip_provider = 'kling', clip_model = 'kling-3.0/1080p' WHERE position = 1;
UPDATE scene SET kind = 'composed', composed_file = 'scene-5.png' WHERE position = 2;
