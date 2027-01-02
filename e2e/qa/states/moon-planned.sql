-- The loose video planned, with a picture for each scene (put `moon-narrated` before).
-- Written by write.py.

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'claude', 'claude-opus-5-6', g.template_version_id, '', '', 'state-plan', 0, 0, v.created_at
FROM video_project v, scene_plan p JOIN generation g ON g.id = p.generation_id JOIN video_project o ON o.id = p.project_id
WHERE v.title = 'Why the Moon drifts away' AND o.title = 'The probe that never came back';
INSERT INTO scene_plan (project_id, id, profile_id, narration_id, generation_id, updated_at)
SELECT v.id, new_id(), v.profile_id, n.id, g.id, v.created_at
FROM video_project v JOIN narration n ON n.project_id = v.id JOIN generation g ON g.project_id = v.id AND g.output = 'state-plan'
WHERE v.title = 'Why the Moon drifts away';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'The Moon low over the sea', 'state-scene-1.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'Why the Moon drifts away';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, image_file, image_generation_id)
SELECT p.id, 0, 0, 1950, 'Voyager left in 1977.', 'The Moon low over the sea', 'The Moon low over the sea', 'Slow push in', 'Slow push in', keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'scene-1.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-1.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'Why the Moon drifts away';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'A dish turned to the sky', 'state-scene-2.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'Why the Moon drifts away';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, image_file, image_generation_id)
SELECT p.id, 1, 1950, 6975, 'The first probe is 24.9 billion kilometers away and the second 20.8.', 'A dish turned to the sky', 'A dish turned to the sky', 'Slow push in', 'Slow push in', keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'scene-2.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-2.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'Why the Moon drifts away';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'People in a dark room', 'state-scene-3.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'Why the Moon drifts away';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, image_file, image_generation_id)
SELECT p.id, 2, 6975, 8895, 'Twenty-five people waited.', 'People in a dark room', 'People in a dark room', 'Slow push in', 'Slow push in', keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'scene-3.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-3.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'Why the Moon drifts away';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'A man at a desk of papers', 'state-scene-4.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'Why the Moon drifts away';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, image_file, image_generation_id)
SELECT p.id, 3, 8895, 12345, 'Carl Sagan said we are made of star stuff.', 'A man at a desk of papers', 'A man at a desk of papers', 'Slow push in', 'Slow push in', keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'scene-4.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-4.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'Why the Moon drifts away';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'A needle falling to zero', 'state-scene-5.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'Why the Moon drifts away';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, image_file, image_generation_id)
SELECT p.id, 4, 12345, 14310, 'The signal faded slowly.', 'A needle falling to zero', 'A needle falling to zero', 'Slow push in', 'Slow push in', keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'scene-5.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-5.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'Why the Moon drifts away';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'An empty chair by a window', 'state-scene-6.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'Why the Moon drifts away';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, image_file, image_generation_id)
SELECT p.id, 5, 14310, 15825, 'Nobody knows why.', 'An empty chair by a window', 'An empty chair by a window', 'Slow push in', 'Slow push in', keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'scene-6.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-6.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'Why the Moon drifts away';
