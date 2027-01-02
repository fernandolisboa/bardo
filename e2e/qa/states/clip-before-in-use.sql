-- The second scene's clip is in use, and the third scene's model is Gemini Omni.
UPDATE video_project SET production_mode = 'premium' WHERE title = 'The probe that never came back';
DELETE FROM scene_clip WHERE position = 3;
UPDATE scene_clip SET slot = 'current';
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE scene SET clip_provider = 'gemini', clip_model = 'gemini-omni-1.2-flash/720p' WHERE position = 2;
