-- Guides of two shots on the probe's scenes: waiting on the first, approved with a final clip on the second and with a draft on the fourth.
-- Written by write.py.

UPDATE scene SET clip_provider = 'higgsfield-plan', clip_model = 'seedance_2_0/1080p', motion_guide = json_object(
    'guide', trim(text_of('e2e/qa/states/media/guide.json'), char(10)), 'renderer', 'rust', 'device', 'cpu',
    'file', (SELECT keep(id, 'e2e/qa/states/media/guide.mp4', 'state-guide-0.mp4') FROM video_project WHERE title = 'The probe that never came back'),
    'sheet', (SELECT keep(id, 'e2e/qa/states/media/guide-sheet.png', 'state-guide-0-sheet.png') FROM video_project WHERE title = 'The probe that never came back'),
    'shape', '9:16', 'length_ms', end_ms - start_ms, 'approved', json('false')) WHERE position = 0 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
DELETE FROM scene_clip WHERE position = 0 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');

UPDATE scene SET clip_provider = 'higgsfield-plan', clip_model = 'seedance_2_0/1080p', motion_guide = json_object(
    'guide', trim(text_of('e2e/qa/states/media/guide.json'), char(10)), 'renderer', 'rust', 'device', 'cpu',
    'file', (SELECT keep(id, 'e2e/qa/states/media/guide.mp4', 'state-guide-1.mp4') FROM video_project WHERE title = 'The probe that never came back'),
    'sheet', (SELECT keep(id, 'e2e/qa/states/media/guide-sheet.png', 'state-guide-1-sheet.png') FROM video_project WHERE title = 'The probe that never came back'),
    'shape', '9:16', 'length_ms', end_ms - start_ms, 'approved', json('true')) WHERE position = 1 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
DELETE FROM scene_clip WHERE position = 1 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'higgsfield-plan', 'seedance_2_0/1080p', g.template_version_id, '', 'The probe rises', 'state-clip-1.mp4', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The probe that never came back';
INSERT INTO scene_clip (plan_id, position, slot, file, seconds, source_image_id, generation_id, draft_handle, draft_model, draft_final)
SELECT s.plan_id, s.position, 'current', keep(v.id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'state-clip-1.mp4'), 8, s.image_generation_id,
    (SELECT id FROM generation WHERE output = 'state-clip-1.mp4'), NULL, NULL, NULL
FROM scene s JOIN scene_plan p ON p.id = s.plan_id JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back' AND s.position = 1;

UPDATE scene SET clip_provider = 'higgsfield-plan', clip_model = 'seedance_2_0/1080p', motion_guide = json_object(
    'guide', trim(text_of('e2e/qa/states/media/guide.json'), char(10)), 'renderer', 'rust', 'device', 'cpu',
    'file', (SELECT keep(id, 'e2e/qa/states/media/guide.mp4', 'state-guide-3.mp4') FROM video_project WHERE title = 'The probe that never came back'),
    'sheet', (SELECT keep(id, 'e2e/qa/states/media/guide-sheet.png', 'state-guide-3-sheet.png') FROM video_project WHERE title = 'The probe that never came back'),
    'shape', '9:16', 'length_ms', end_ms - start_ms, 'approved', json('true')) WHERE position = 3 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
DELETE FROM scene_clip WHERE position = 3 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'higgsfield-plan', 'seedance_2_0/480p', g.template_version_id, '', 'The probe rises', 'state-clip-3.mp4', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The probe that never came back';
INSERT INTO scene_clip (plan_id, position, slot, file, seconds, source_image_id, generation_id, draft_handle, draft_model, draft_final)
SELECT s.plan_id, s.position, 'current', keep(v.id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'state-clip-3.mp4'), 8, s.image_generation_id,
    (SELECT id FROM generation WHERE output = 'state-clip-3.mp4'), 'state-draft', 'higgsfield-plan:seedance_2_0/1080p', 'upscale'
FROM scene s JOIN scene_plan p ON p.id = s.plan_id JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back' AND s.position = 3;
