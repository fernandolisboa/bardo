-- No scene has a clip, each drawn one is made with Kling 3.0 at 1080p, and the video has no cap.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
DELETE FROM scene_clip;
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE scene SET clip_provider = 'kling', clip_model = 'kling-3.0/1080p' WHERE position IN (0, 1, 2, 3);
