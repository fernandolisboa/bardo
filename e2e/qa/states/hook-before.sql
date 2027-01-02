-- A video that was started with Kling 2.6 at 720p for its hook; one scene of the hook has its clip, and the video has no cap.
UPDATE scene SET end_ms = 2400 WHERE position = 0;
UPDATE scene SET start_ms = 2400, end_ms = 6000 WHERE position = 1;
UPDATE scene SET start_ms = 6000, end_ms = 10400 WHERE position = 2;
UPDATE scene SET start_ms = 10400 WHERE position = 3;
DELETE FROM scene_clip WHERE position <> 1;
UPDATE scene_clip SET slot = 'current';
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE video_project SET spend_cap_kind = 'off', hook_model = 'kling-2.6/720p' WHERE title = 'The probe that never came back';
