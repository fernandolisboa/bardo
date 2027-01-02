-- The video is *All animated, premium* with no cap and no clip yet, and its second scene picked Kling 2.6.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
DELETE FROM scene_clip;
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE scene SET clip_provider = 'kling', clip_model = 'kling-2.6/720p' WHERE position = 1;
