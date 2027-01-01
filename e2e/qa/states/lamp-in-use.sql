-- After lamp-planned: the product in use drawn with the lamp's photo and animated, and neither looked at yet.
-- Written by write.py.

UPDATE scene SET product_checks = '1,0,-,-' WHERE position = 1 AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The lamp that makes your desk a set');
INSERT INTO scene_clip (plan_id, position, slot, file, seconds, source_image_id, generation_id)
SELECT s.plan_id, s.position, 'current', keep(p.project_id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'clip-state.mp4'), 8, s.image_generation_id, s.image_generation_id
FROM scene s JOIN scene_plan p ON p.id = s.plan_id WHERE s.position = 1 AND s.plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The lamp that makes your desk a set');
