-- The probe's fourth scene shows three people (with a portrait, from the words alone, not drawn yet) and a mug with its picture; its second, the first of them and the mug.
-- Written by write.py.

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'the engineer', 'state-portrait-0.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The probe that never came back';
INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only, portrait_file, portrait_generation_id)
SELECT p.id, 0, 'the engineer', 'a woman of about fifty with grey hair in a bun, round glasses, a thin face, a beige cardigan over a white blouse', 'a woman of about fifty with grey hair in a bun, round glasses, a thin face, a beige cardigan over a white blouse', 'person', 0, keep(v.id, 'e2e/qa/cassettes/media/cast-engineer.png', 'state-portrait-0.png'), (SELECT id FROM generation WHERE output = 'state-portrait-0.png')
FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only, portrait_file, portrait_generation_id)
SELECT p.id, 1, 'the night guard', 'a tall man of about sixty with a grey moustache and a dark blue uniform', 'a tall man of about sixty with a grey moustache and a dark blue uniform', 'person', 1, NULL, NULL
FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only, portrait_file, portrait_generation_id)
SELECT p.id, 2, 'the student', 'a young man with curly hair and a yellow jumper', 'a young man with curly hair and a yellow jumper', 'person', 0, NULL, NULL
FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'the blue mug', 'state-portrait-3.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The probe that never came back';
INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only, portrait_file, portrait_generation_id)
SELECT p.id, 3, 'the blue mug', 'a squat enamel mug, 9 cm tall, cobalt blue with a white rim and a chip on the handle', 'a squat enamel mug, 9 cm tall, cobalt blue with a white rim and a chip on the handle', 'object', 0, keep(v.id, 'e2e/qa/cassettes/media/cast-mug.png', 'state-portrait-3.png'), (SELECT id FROM generation WHERE output = 'state-portrait-3.png')
FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';

UPDATE scene SET cast_members = '0,1,2,3', image_portraits = '0:' || (SELECT id FROM generation WHERE output = 'state-portrait-0.png') || ',1:-,2:-,3:'
    || (SELECT id FROM generation WHERE output = 'state-portrait-3.png') WHERE position = 3 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
UPDATE scene SET cast_members = '0,3', image_portraits = '0:' || (SELECT id FROM generation WHERE output = 'state-portrait-0.png') || ',3:'
    || (SELECT id FROM generation WHERE output = 'state-portrait-3.png') WHERE position = 1 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
