-- Two scenes have no clip, one on Kling and one on BytePlus; the other two drawn ones have theirs, and the video has no cap.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
UPDATE scene_clip SET slot = 'current';
DELETE FROM scene_clip WHERE position < 2;
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE scene SET clip_provider = 'kling', clip_model = 'kling-3.0/1080p' WHERE position = 0;
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-5/1080p' WHERE position = 1;
UPDATE scene SET kind = 'composed', composed_file = 'scene-5.png' WHERE position = 2;
