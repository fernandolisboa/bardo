-- A plan whose first scene is custom, its clip made from other colors, and the others drawn.
-- Written by write.py.

DELETE FROM scene_plan WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The cosmonaut who was erased');
DELETE FROM narration WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The cosmonaut who was erased');
INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, 'A satellite as small as a car left for the edge of the map. Its dish was made to whisper across the dark. For years the whisper was all we had.', created_at FROM video_project WHERE title = 'The cosmonaut who was erased'
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;
INSERT INTO narration (project_id, id, profile_id, text, source, voice_provider, voice_id, voice_name, stability, similarity,
    style, speed, billed_characters, model, audio_file, duration_ms, generated_at)
SELECT id, new_id(), profile_id, 'A satellite as small as a car left for the edge of the map. Its dish was made to whisper across the dark. For years the whisper was all we had.', 'generated', 'elevenlabs', 'voice-archivist', 'Archivist', 50, 75, 0, 100,
    143, 'eleven_v4', keep(id, 'e2e/qa/cassettes/media/voice-moon.mp3', 'narration-state.mp3'), 11685, created_at
FROM video_project WHERE title = 'The cosmonaut who was erased';
INSERT INTO narration_word (narration_id, position, text_start, text_end, start_ms, end_ms)
SELECT n.id, w.key, w.value ->> 0, w.value ->> 1, w.value ->> 2, w.value ->> 3
FROM narration n JOIN video_project v ON v.id = n.project_id, json_each('[[0,1,120,305],[2,11,345,890],[12,14,930,1160],[15,20,1200,1565],[21,23,1605,1835],[24,25,1875,2060],[26,29,2100,2375],[30,34,2415,2735],[35,38,2775,3050],[39,42,3090,3365],[43,47,3405,3725],[48,50,3765,3995],[51,54,4035,4310],[55,59,4350,4670],[60,63,5010,5285],[64,68,5325,5645],[69,72,5685,5960],[73,77,6000,6320],[78,80,6360,6590],[81,88,6630,7085],[89,95,7125,7535],[96,99,7575,7850],[100,105,7890,8255],[106,109,8595,8870],[110,115,8910,9275],[116,119,9315,9590],[120,127,9630,10085],[128,131,10125,10400],[132,135,10440,10715],[136,138,10755,10985],[139,143,11025,11345]]') w WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'claude', 'claude-opus-5-6', g.template_version_id, '', '', 'state-plan', 0, 0, v.created_at
FROM video_project v, scene_plan p JOIN generation g ON g.id = p.generation_id JOIN video_project o ON o.id = p.project_id
WHERE v.title = 'The cosmonaut who was erased' AND o.title = 'The probe that never came back';
INSERT INTO scene_plan (project_id, id, profile_id, narration_id, generation_id, updated_at)
SELECT v.id, new_id(), v.profile_id, n.id, g.id, v.created_at
FROM video_project v JOIN narration n ON n.project_id = v.id JOIN generation g ON g.project_id = v.id AND g.output = 'state-plan'
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, custom, kind)
SELECT p.id, 0, 0, 5010, 'A satellite as small as a car left for the edge of the map.', 'A small craft leaving a large sphere.', 'A small craft leaving a large sphere.', 'Slow push in', 'Slow push in', '{"format": 1, "subject": "A small craft leaving a large sphere.", "former": "drawn", "in_use": {"page": "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><style>\nbody{margin:0;width:1080px;height:1920px;background:linear-gradient(var(--ground),var(--ground2))}\nsvg{position:absolute;inset:0}\ntext{font-family:Barlow;font-weight:700;font-size:84px;fill:var(--ink)}\n.in{animation:in .4s both}\n@keyframes in{from{opacity:0}}\n</style></head><body><svg viewBox=\"0 0 1080 1920\" width=\"1080\" height=\"1920\">\n<path d=\"M120 1180H960\" stroke=\"var(--muted)\" stroke-width=\"10\" class=\"in\" style=\"animation-delay:var(--w0)\"/>\n<circle cx=\"540\" cy=\"860\" r=\"220\" stroke=\"var(--accent)\" stroke-width=\"26\" fill=\"none\" class=\"in\" style=\"animation-delay:var(--w2)\"/>\n<text x=\"120\" y=\"480\" class=\"in\" style=\"animation-delay:var(--w13)\">To the edge</text>\n</svg></body></html>", "contract": 1, "shape": "9:16", "faces": "poster", "language": "en", "slots": {"slots": [{"slot": 0, "at": 0, "word": "a"}, {"slot": 2, "at": 2, "word": "as"}, {"slot": 13, "at": 13, "word": "map"}]}, "writer": {"provider": "claude", "model": "claude-opus-5-6"}, "checker": {"provider": "claude", "model": "claude-opus-5-6"}, "corrections": 0, "clip": {"file": "custom-used.mp4", "fingerprint": "state", "length_ms": 8000, "browser": "Edge 149"}}}', 'custom'
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'A dish under the stars', 'state-scene-2.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, custom, kind, image_file, image_generation_id)
SELECT p.id, 1, 5010, 8595, 'Its dish was made to whisper across the dark.', 'A dish under the stars', 'A dish under the stars', 'Slow push in', 'Slow push in', NULL, 'drawn', keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'scene-2.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-2.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'A dish under the stars', 'state-scene-3.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, custom, kind, image_file, image_generation_id)
SELECT p.id, 2, 8595, 11685, 'For years the whisper was all we had.', 'A dish under the stars', 'A dish under the stars', 'Slow push in', 'Slow push in', NULL, 'drawn', keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'scene-3.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-3.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

SELECT keep(id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'custom-used.mp4') FROM video_project WHERE title = 'The cosmonaut who was erased';
