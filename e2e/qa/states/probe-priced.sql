-- The probe's first scene shows someone with a portrait and is animated by a model that takes a motion guide: every button of a scene that spends is there.
-- Written by write.py.

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'the engineer', 'state-portrait.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The probe that never came back';

INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only, portrait_file, portrait_generation_id)
SELECT p.id, 0, 'the engineer', 'a woman of about fifty with grey hair in a bun', 'a woman of about fifty with grey hair in a bun', 'person', 0, keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'state-portrait.png'), (SELECT id FROM generation WHERE output = 'state-portrait.png')
FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
UPDATE scene SET cast_members = '0', image_portraits = '0:' || (SELECT id FROM generation WHERE output = 'state-portrait.png'), clip_provider = 'higgsfield-plan', clip_model = 'seedance_2_0/1080p'
WHERE position = 0 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
