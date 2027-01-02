-- Two scenes have no clip, one on Kling and one on BytePlus; the other two drawn ones have theirs, and the video has no cap.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
CREATE TEMP TABLE g3 AS SELECT * FROM generation WHERE id = (SELECT generation_id FROM scene_clip WHERE position = 1);
UPDATE g3 SET id = 'a0000000-0000-4000-8000-000000000003';
INSERT INTO generation SELECT * FROM g3;
INSERT INTO scene_clip (plan_id, position, slot, file, seconds, source_image_id, generation_id, stretch_percent) SELECT s.plan_id, s.position, 'current', c.file, c.seconds, s.image_generation_id, 'a0000000-0000-4000-8000-000000000003', 0 FROM scene s, scene_clip c WHERE c.position = 1 AND s.position = 2;
UPDATE scene_clip SET slot = 'current';
DELETE FROM scene_clip WHERE position < 2;
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE scene SET clip_provider = 'kling', clip_model = 'kling-3.0/1080p' WHERE position = 0;
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-5/1080p' WHERE position = 1;
