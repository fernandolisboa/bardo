-- Three scenes of 2.4, 3.6 and 4.4 seconds start in the first ten, none has a clip, and the video has no cap.
UPDATE scene SET end_ms = 2400 WHERE position = 0;
UPDATE scene SET start_ms = 2400, end_ms = 6000 WHERE position = 1;
UPDATE scene SET start_ms = 6000, end_ms = 10400 WHERE position = 2;
UPDATE scene SET start_ms = 10400 WHERE position = 3;
DELETE FROM scene_clip;
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE video_project SET spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
