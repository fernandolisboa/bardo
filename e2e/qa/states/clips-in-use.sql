-- Every clip in use, the scenes on Kling 4.0 and Seedance 2.6 Flash.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
UPDATE scene_clip SET slot = 'current';
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE scene SET clip_provider = 'kling', clip_model = 'kling-4.0/720p' WHERE position = 0;
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-6-flash/1080p' WHERE position IN (1, 3);
