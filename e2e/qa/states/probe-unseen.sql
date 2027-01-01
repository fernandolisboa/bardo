-- The probe with a plan and three pictures a run ahead made and nobody looked at.
-- Written by write.py.

INSERT INTO unseen (project_id, kind, thing_id, made_at)
SELECT p.project_id, 'plan', p.generation_id, p.updated_at FROM scene_plan p WHERE p.id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
INSERT INTO unseen (project_id, kind, thing_id, made_at)
SELECT p.project_id, 'picture', s.image_generation_id, p.updated_at FROM scene s JOIN scene_plan p ON p.id = s.plan_id
WHERE s.position IN (0, 1, 3) AND s.image_generation_id IS NOT NULL AND p.id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
