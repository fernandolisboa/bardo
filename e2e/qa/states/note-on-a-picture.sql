-- The fourth scene has no clip and a serious note open on its picture; the video has no cap.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
DELETE FROM scene_clip WHERE position = 3;
UPDATE scene_clip SET slot = 'current';
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
