-- The probe with a notice of each kind: its pictures in another style and with an older face, a job that failed and things nobody looked at.
-- Written by write.py.

INSERT INTO unseen (project_id, kind, thing_id, made_at)
SELECT p.project_id, 'plan', p.generation_id, p.updated_at FROM scene_plan p WHERE p.id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
INSERT INTO unseen (project_id, kind, thing_id, made_at)
SELECT p.project_id, 'picture', s.image_generation_id, p.updated_at FROM scene s JOIN scene_plan p ON p.id = s.plan_id
WHERE s.position IN (0, 1, 3) AND s.image_generation_id IS NOT NULL AND p.id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');

UPDATE video_project SET visual_style = 'noir' WHERE title = 'The probe that never came back';

INSERT INTO scene_cast (plan_id, position, name, generated_description, description, portrait_file, portrait_generation_id)
SELECT p.id, 0, 'The engineer', 'A woman of forty in a white coat.', 'A woman of forty in a white coat.', keep(p.project_id, 'e2e/qa/cassettes/media/picture-tall.png', 'portrait-state.png'), (SELECT image_generation_id FROM scene WHERE plan_id = p.id AND position = 0)
FROM scene_plan p WHERE p.id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
UPDATE scene SET cast_members = '0', image_portraits = '0:-' WHERE position IN (1, 3) AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
INSERT INTO job (id, profile_id, kind, payload, state, progress, attempts, failure_kind, failure_detail, owner_project_id, project_name, channel_name, video_title)
SELECT new_id(), profile_id, kind, payload, 'failed', 200, 4, 'provider_unavailable', 'The provider did not answer.', owner_project_id, project_name, channel_name, video_title
FROM job WHERE kind = 'scene_images' AND state = 'done' AND video_title = 'The probe that never came back' LIMIT 1;
