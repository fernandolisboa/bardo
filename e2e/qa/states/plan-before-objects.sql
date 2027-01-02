-- The probe's plan as it was kept before recurring objects: one face, drawn, and no object anywhere.
-- Written by write.py.

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'the engineer', 'state-portrait-0.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The probe that never came back';
INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only, portrait_file, portrait_generation_id)
SELECT p.id, 0, 'the engineer', 'a woman of about fifty with grey hair in a bun, round glasses, a thin face, a beige cardigan over a white blouse', 'a woman of about fifty with grey hair in a bun, round glasses, a thin face, a beige cardigan over a white blouse', 'person', 0, keep(v.id, 'e2e/qa/cassettes/media/cast-engineer.png', 'state-portrait-0.png'), (SELECT id FROM generation WHERE output = 'state-portrait-0.png')
FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';

UPDATE scene SET cast_members = '0', image_portraits = '0:' || (SELECT id FROM generation WHERE output = 'state-portrait-0.png') WHERE position >= 2 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
